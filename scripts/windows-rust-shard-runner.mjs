// A single Cargo compilation feeds immutable, source-bound executable shards.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createHash } from 'node:crypto';
import { spawn, spawnSync } from 'node:child_process';
import { StringDecoder } from 'node:string_decoder';
import { fileURLToPath } from 'node:url';
import { RUST_SHARD_COUNT, partitionNames, validatePartition, aggregateHarness } from './windows-rust-shards.mjs';
import { coverageArtifactName, JOB_FREE_TESTS, UNELEVATED_TESTS, VALIDATION_POLICY, REPORT_FILENAME, parseLibtestListing, parseLibtestResult, validateNativeCoverage, readNativeCoverageArtifact } from './windows-native-validation.mjs';

const POLICY = 'same-source-compiled-rust-shards-v1';
const SHARD_COUNT = RUST_SHARD_COUNT;
const MAX_LOG = 64 * 1024 * 1024;
const MAX_JSON = 8 * 1024 * 1024;
export const HARNESS_TIMEOUT_MS = 20 * 60 * 1000;
export const SHARD_BUDGET_MS = 25 * 60 * 1000;
const MAX_FAILURE_NAMES = 16;
const MAX_FAILURE_DIAGNOSTIC_BYTES = 8 * 1024;
const BOUND_FILES = ['src-tauri/Cargo.lock', '.github/workflows/ci.yml', '.github/actions/upload-evidence/action.yml', '.github/actions/upload-evidence/verify.mjs', 'scripts/windows-rust-tests.ps1', 'scripts/windows-rust-shard-runner.mjs', 'scripts/windows-rust-shards.mjs', 'scripts/windows-native-validation.mjs', 'scripts/windows-native-scope.json', 'scripts/windows-ordinary-preflight.mjs', 'scripts/ci-rust-job-gate.mjs', 'scripts/ci-build-metrics.mjs', 'scripts/prepare-conpty.mjs', 'src-tauri/conpty/manifest.json'];
const scope = JSON.parse(fs.readFileSync(new URL('./windows-native-scope.json', import.meta.url), 'utf8'));
const hash = data => createHash('sha256').update(data).digest('hex');
function requireThat(ok, message) { if (!ok) throw new Error(`Rust runner: ${message}`); }
function equal(a, b) { return a.length === b.length && a.every(n => b.includes(n)); }
function identity(h) { return `${h.identity.kind}:${h.identity.name}`; }
function readFile(filename, maximum = MAX_LOG) {
  const stat = fs.lstatSync(filename);
  requireThat(stat.isFile() && !stat.isSymbolicLink() && stat.size > 0 && stat.size <= maximum, `file missing, linked, empty or oversized: ${filename}`);
  return fs.readFileSync(filename);
}
function readJson(filename) { return JSON.parse(readFile(filename, MAX_JSON).toString('utf8').replace(/^\uFEFF/, '')); }
function writeJson(filename, value) { fs.mkdirSync(path.dirname(filename), { recursive: true }); fs.writeFileSync(filename, JSON.stringify(value, null, 2) + '\n'); }
function relativeFile(root, relative) {
  requireThat(typeof relative === 'string' && relative.length < 1000 && !relative.includes('\\') && !relative.includes('\0') && !path.posix.isAbsolute(relative) && relative.split('/').every(s => s && s !== '.' && s !== '..'), 'unsafe relative file');
  const filename = path.join(root, ...relative.split('/'));
  requireThat(fs.realpathSync(filename).startsWith(fs.realpathSync(root) + path.sep), 'file escaped artifact');
  return filename;
}
function fileRecord(root, relative) { const data = readFile(relativeFile(root, relative), 2 * 1024 * 1024 * 1024); return { path: relative, bytes: data.length, sha256: hash(data) }; }
function verifyFile(root, file) {
  requireThat(file && Number.isSafeInteger(file.bytes) && file.bytes > 0 && /^[a-f0-9]{64}$/.test(file.sha256), 'invalid bundle file descriptor');
  const actual = fileRecord(root, file.path);
  requireThat(actual.bytes === file.bytes && actual.sha256 === file.sha256, `bundle file hash/size mismatch: ${file.path}`);
}
function invoke(command, args, root, environment) {
  const start = process.hrtime.bigint();
  const child = spawnSync(command, args, { cwd: root, env: environment, encoding: 'utf8', maxBuffer: MAX_LOG, windowsHide: true });
  const output = ((child.stdout ?? '') + (child.stderr ?? '')).replaceAll('\r\n', '\n');
  return { output, exitCode: child.status ?? 1, durationSeconds: Number(process.hrtime.bigint() - start) / 1e9, error: child.error ? String(child.error.message) : child.signal ? `terminated by ${child.signal}` : null };
}
// Raw output is archived incrementally. Advisory progress admits only assigned
// names; captured assertions and worker output never become public diagnostics.
export async function executeHarness(command, args, options) {
  const timeoutMs = options.timeoutMs ?? HARNESS_TIMEOUT_MS;
  requireThat(Number.isSafeInteger(timeoutMs) && timeoutMs > 0 && timeoutMs <= HARNESS_TIMEOUT_MS, 'execution deadline must not exceed twenty minutes');
  const started = process.hrtime.bigint(), chunks = [], pending = new Set(options.assignedNames);
  const logfile = fs.openSync(options.executionLog, 'w');
  let bytes = 0, timedOut = false, error = null, exited = false, settled = false, stopping = false, deadline, forceClose, heartbeat;
  const elapsed = () => Number(process.hrtime.bigint() - started) / 1e9;
  return await new Promise(resolve => {
    const child = spawn(command, args, { cwd: options.root, env: options.environment, windowsHide: true, stdio: ['ignore', 'pipe', 'pipe'] });
    function progress(phase) { options.onProgress?.({ ...phase, elapsedSeconds: elapsed() }); }
    function finish(code, signal) {
      if (settled) return;
      settled = true; clearTimeout(deadline); clearTimeout(forceClose); clearInterval(heartbeat);
      child.stdout.destroy(); child.stderr.destroy(); fs.closeSync(logfile);
      resolve({ output: Buffer.concat(chunks, bytes).toString('utf8'), exitCode: timedOut ? 124 : error ? 1 : code ?? 1,
        durationSeconds: elapsed(), error: error ?? (signal ? `terminated by ${signal}` : null), timedOut,
        outputIncomplete: timedOut || !!error || !!signal, timeoutMs, pendingNames: [...pending] });
    }
    function stop(reason) {
      error ??= reason;
      if (stopping) return;
      stopping = true;
      if (!exited && child.pid) {
        // Kill this owned harness tree, including workers holding inherited pipes.
        if (process.platform === 'win32') spawnSync('taskkill.exe', ['/PID', String(child.pid), '/T', '/F'], { windowsHide: true, timeout: 5000, maxBuffer: 64 * 1024 });
        child.kill('SIGKILL');
      }
      forceClose ??= setTimeout(() => finish(null, null), 5000);
    }
    const assigned = new Set(options.assignedNames), running = new Set();
    function inspect(line) {
      const match = /^test (.+) \.\.\. (ok|FAILED|ignored|bench:)/.exec(line);
      const slow = /^test (.+) has been running for over 60 seconds$/.exec(line);
      const active = /^test (.+) \.\.\. $/.exec(line);
      const name = match?.[1] ?? slow?.[1] ?? active?.[1];
      if (!name || !assigned.has(name) || /[\u0000-\u001f\u007f-\u009f\u2028\u2029]/u.test(name)) return;
      if (match) {
        if (!pending.has(name)) return;
        pending.delete(name); running.delete(name);
        progress({ name, status: match[2] === 'bench:' ? 'measured' : match[2] });
      } else if (slow || !running.has(name)) {
        running.add(name); progress({ name, status: 'running', slow: !!slow });
      }
    }
    for (const stream of [child.stdout, child.stderr]) {
      const decoder = new StringDecoder('utf8');
      let line = '', overflow = false;
      stream.on('data', chunk => {
        if (settled) return;
        try {
          const remaining = MAX_LOG - bytes, retained = chunk.subarray(0, remaining);
          if (retained.length) { fs.writeSync(logfile, retained); chunks.push(retained); bytes += retained.length; }
          if (chunk.length > remaining) { stop('harness output exceeded the 64 MiB capture limit'); return; }
          for (const character of decoder.write(chunk)) {
            if (character === '\n') { if (!overflow) inspect(line.replace(/\r$/, '')); line = ''; overflow = false; }
            else if (line.length < 4096) line += character;
            else overflow = true;
          }
          if (!overflow) inspect(line.replace(/\r$/, ''));
        } catch (failure) { stop(String(failure.message)); }
      });
    }
    child.on('error', failure => stop(`harness process error: ${failure.message}`));
    child.on('exit', () => { exited = true; });
    child.on('close', (code, signal) => finish(code, signal));
    deadline = setTimeout(() => { timedOut = true; stop(`harness exceeded execution deadline of ${timeoutMs}ms`); }, timeoutMs);
    heartbeat = setInterval(() => {
      try { progress({ status: 'heartbeat', pendingNames: [...pending] }); }
      catch (failure) { stop(String(failure.message)); }
    }, 60 * 1000);
  });
}
// Advisory only: never expose captured stdout/panic bodies or use these names
// to qualify a shard. The untouched execution log remains the evidence source.
export function shardFailureDiagnostics(output, assignedNames, executionPath, outputIncomplete = false) {
  const diagnostic = { names: [], complete: false, truncated: 0, rejected: 0,
    executionLog: { path: executionPath, sha256: hash(output), bytes: Buffer.byteLength(output, 'utf8') } };
  const text = output.replaceAll('\r\n', '\n');
  const summaries = [...text.matchAll(/^test result: (ok|FAILED)\. \d+ passed; (\d+) failed; \d+ ignored; \d+ measured; \d+ filtered out; finished in \d+(?:\.\d+)?s(?:\n|$)/gm)];
  if (!summaries.length) return diagnostic;
  const summary = summaries.at(-1), failed = Number(summary[2]);
  const terminal = !text.slice(summary.index + summary[0].length).trim();
  const prefix = text.slice(0, summary.index), sections = [...prefix.matchAll(/^failures:$/gm)];
  if (!failed) {
    diagnostic.complete = !outputIncomplete && terminal && summaries.length === 1 && summary[1] === 'ok' && sections.length === 0;
    return diagnostic;
  }
  // Only the final list immediately before the terminal outer summary qualifies.
  if (!terminal || sections.length < 2) return diagnostic;
  const rows = prefix.slice(sections.at(-1).index + 'failures:'.length).split('\n').filter(line => line.trim());
  const assigned = new Set(assignedNames), candidates = new Set();
  for (const row of rows) {
    const match = /^ {4}(.+)$/.exec(row), name = match?.[1];
    if (!name || !assigned.has(name) || name.length > 500 || /[\u0000-\u001f\u007f-\u009f\u2028\u2029]/u.test(name) || candidates.has(name)) {
      ++diagnostic.rejected;
      continue;
    }
    candidates.add(name);
    if (diagnostic.names.length < MAX_FAILURE_NAMES) diagnostic.names.push(name);
    else ++diagnostic.truncated;
  }
  // Extra summaries/sections include nested worker stdout; never call it complete.
  diagnostic.complete = !outputIncomplete && summaries.length === 1 && sections.length === 2 && summary[1] === 'FAILED'
    && candidates.size === failed && diagnostic.rejected === 0 && diagnostic.truncated === 0;
  while (Buffer.byteLength(JSON.stringify(diagnostic), 'utf8') > MAX_FAILURE_DIAGNOSTIC_BYTES && diagnostic.names.length) {
    diagnostic.names.pop();
    ++diagnostic.truncated;
    diagnostic.complete = false;
  }
  return diagnostic;
}
function context(options) {
  const root = fs.realpathSync(options.root ?? process.cwd());
  const environment = options.environment ?? process.env;
  const sourceSha = environment.GITHUB_SHA, runId = environment.GITHUB_RUN_ID, runAttempt = Number(environment.GITHUB_RUN_ATTEMPT);
  coverageArtifactName(sourceSha, runId, runAttempt);
  const checkout = invoke('git', ['rev-parse', 'HEAD'], root, environment);
  requireThat(checkout.exitCode === 0 && checkout.output.trim() === sourceSha, 'checkout source binding mismatch');
  return { root, testCwd: path.join(root, 'src-tauri'), environment, sourceSha, runId: String(runId), runAttempt };
}
function sameBinding(value, expected) {
  requireThat(value?.sourceSha === expected.sourceSha && value.runId === expected.runId && value.runAttempt === expected.runAttempt, 'source/run/attempt binding mismatch');
}
export function bundleArtifactName(sourceSha, runId, runAttempt) { coverageArtifactName(sourceSha, runId, runAttempt); return `windows-rust-bundle-${sourceSha}-${runId}-${runAttempt}`; }
export function shardArtifactName(sourceSha, runId, runAttempt, index) {
  requireThat(Number.isInteger(index) && index >= 0 && index < SHARD_COUNT, 'invalid shard index');
  coverageArtifactName(sourceSha, runId, runAttempt);
  return `windows-rust-shard-${index}-${sourceSha}-${runId}-${runAttempt}`;
}
function planDigest(plan) { const { planHash, ...body } = plan; return hash(JSON.stringify(body)); }
function selection(full, ignored, kind, inJob, elevated) {
  const names = full.map(t => t.name);
  requireThat(ignored.every(n => names.includes(n)), 'ignored inventory outside full inventory');
  if (kind === 'lib') {
    requireThat(JOB_FREE_TESTS.every(n => names.includes(n) && !ignored.includes(n)), 'reviewed Job-free policy drift');
    requireThat(UNELEVATED_TESTS.every(n => names.includes(n) && !ignored.includes(n)), 'reviewed unelevated policy drift');
  } else requireThat(!names.some(n => JOB_FREE_TESTS.includes(n) || UNELEVATED_TESTS.includes(n)), 'host-specific test outside library');
  const excluded = kind === 'lib' ? [...(inJob ? JOB_FREE_TESTS : []), ...(elevated ? UNELEVATED_TESTS : [])] : [];
  requireThat(excluded.every(n => !names.some(other => other !== n && other.includes(n))), 'full-name skip substring collision');
  const selected = names.filter(n => !excluded.includes(n));
  if (kind === 'lib') {
    requireThat([...scope.requiredSelectedTests, ...scope.ordinaryRequiredSelectedTests].every(n => selected.includes(n) && !ignored.includes(n)), 'required ordinary/Wry admission/cleanup test not selected');
    requireThat(full.some(t => t.type === 'test' && selected.includes(t.name) && !ignored.includes(t.name)), 'library selected nonignored inventory empty');
  }
  return { selected, excluded };
}
function logNames(name) { return Object.fromEntries(['full', 'ignored', 'selected', 'execution'].map(phase => [phase, `logs/${name}-${phase}.log`])); }
function inventory(executable, args, context, filename) {
  const result = invoke(executable, [...args, '--list', '--format', 'pretty'], context.testCwd, context.environment);
  fs.writeFileSync(filename, result.output);
  requireThat(result.exitCode === 0 && !result.error, `inventory failed: ${executable}`);
  return parseLibtestListing(result.output);
}
function targetsFromCargo(filename, root) {
  const records = readFile(filename).toString('utf8').replace(/^\uFEFF/, '').split(/\r?\n/).filter(l => l.trim()).map(l => JSON.parse(l));
  const finished = records.filter(r => r.reason === 'build-finished');
  requireThat(finished.length === 1 && finished[0].success === true, 'successful Cargo build-finished record missing');
  const manifest = path.join(root, 'src-tauri/Cargo.toml');
  const targets = records.filter(r => r.reason === 'compiler-artifact' && r.profile?.test === true && r.executable && path.resolve(r.manifest_path) === manifest);
  const distinct = [...new Map(targets.map(r => [path.resolve(r.executable), r])).values()];
  return distinct.map(r => {
    const kinds = r.target.kind.filter(k => ['lib', 'bin', 'test'].includes(k));
    requireThat(kinds.length === 1, 'unsupported default Cargo test target');
    const executable = path.relative(root, path.resolve(r.executable)).split(path.sep).join('/');
    requireThat(/^src-tauri\/target\/debug\/deps\/[^/]+\.exe$/i.test(executable), 'compiled executable outside original debug/deps location');
    return { identity: { name: r.target.name, kind: kinds[0] }, executable };
  });
}
function assertHarnessIdentities(harnesses) {
  requireThat(Array.isArray(harnesses) && harnesses.length === scope.harnesses.length && new Set(harnesses.map(identity)).size === scope.harnesses.length && equal(harnesses.map(identity), scope.harnesses.map(h => `${h.kind}:${h.name}`)), 'original four-harness identity mismatch');
}
function bundleLocation(options, root) { return path.resolve(options.bundle ?? path.join(root, 'src-tauri/target/ci-rust-bundle')); }
function conptyRuntimeNames(root) {
  const files = readJson(path.join(root, 'src-tauri/conpty/manifest.json')).files;
  requireThat(Array.isArray(files) && files.length > 0 && files.length <= 16 && files.every(f => typeof f.name === 'string' && /^[A-Za-z0-9][A-Za-z0-9_.-]*$/.test(f.name)) && new Set(files.map(f => f.name.toLowerCase())).size === files.length, 'invalid checked-in ConPTY runtime inventory');
  return files.map(f => f.name);
}
function conptyRuntimePaths(root) { return ['debug', 'debug/deps'].flatMap(directory => conptyRuntimeNames(root).map(name => `src-tauri/target/${directory}/${name}`)); }

export function createPlan(options = {}) {
  requireThat(typeof options.inJob === 'boolean', 'explicit successful Job observation required');
  requireThat(typeof options.elevated === 'boolean', 'explicit successful elevation observation required');
  const c = context(options), bundle = bundleLocation(options, c.root);
  fs.mkdirSync(path.join(bundle, 'logs'), { recursive: true });
  requireThat(!fs.existsSync(path.join(bundle, 'plan.json')), 'compile plan already exists');
  const cargoJson = path.resolve(options.cargoJson ?? path.join(c.root, 'src-tauri/target/ci-test-artifacts.jsonl'));
  const targets = targetsFromCargo(cargoJson, c.root); assertHarnessIdentities(targets);
  const rustc = invoke('rustc', ['-Vv'], c.root, c.environment);
  requireThat(rustc.exitCode === 0 && /^rustc \S+/m.test(rustc.output), 'compiler version observation failed');
  const docExitCode = options.docExitCode ?? 0;
  requireThat(Number.isSafeInteger(docExitCode), 'invalid doctest exit code');
  const docResult = { exitCode: docExitCode, ...parseLibtestResult(readFile(path.join(bundle, 'logs/doctests.log')).toString('utf8')) };
  requireThat(docExitCode === 0 && docResult.failed === 0 && docResult.filteredOut === 0, 'compile doctests failed or filtered');
  const doctests = { command: 'cargo test --locked --doc', exitCode: docExitCode, result: docResult, logs: ['logs/doctests.log'] };
  writeJson(path.join(bundle, 'doc.result.json'), doctests);
  const plan = {
    schema: 1, policy: POLICY, sourceSha: c.sourceSha, runId: c.runId, runAttempt: c.runAttempt,
    artifactName: bundleArtifactName(c.sourceSha, c.runId, c.runAttempt), checkoutRoot: c.root, shardCount: SHARD_COUNT,
    host: { jobQuerySucceeded: true, inJob: options.inJob, elevationQuerySucceeded: true, elevated: options.elevated },
    compiler: { rustcVerbose: rustc.output.trim(), rustupToolchain: c.environment.RUSTUP_TOOLCHAIN ?? null, profileDevDebug: c.environment.CARGO_PROFILE_DEV_DEBUG ?? null, profileTestDebug: c.environment.CARGO_PROFILE_TEST_DEBUG ?? null, runnerOs: c.environment.RUNNER_OS ?? process.platform, runnerArch: c.environment.RUNNER_ARCH ?? process.arch, imageOs: c.environment.ImageOS ?? null, imageVersion: c.environment.ImageVersion ?? null },
    contentHashes: BOUND_FILES.map(relative => fileRecord(c.root, relative)), cargoJsonHash: hash(readFile(cargoJson)),
    harnesses: [], doctests, files: [],
  };
  for (const target of targets.sort((a, b) => scope.harnesses.findIndex(h => h.name === a.identity.name) - scope.harnesses.findIndex(h => h.name === b.identity.name))) {
    const executable = relativeFile(c.root, target.executable), logs = logNames(target.identity.name);
    const full = inventory(executable, [], c, path.join(bundle, logs.full));
    const ignored = inventory(executable, ['--ignored'], c, path.join(bundle, logs.ignored)).map(t => t.name);
    const policy = selection(full, ignored, target.identity.kind, options.inJob, options.elevated);
    const selected = inventory(executable, policy.excluded.flatMap(n => ['--skip', n]), c, path.join(bundle, logs.selected));
    requireThat(equal(selected.map(t => t.name), policy.selected) && selected.every(t => full.some(f => f.name === t.name && f.type === t.type)), 'compile selection differs from exact policy');
    plan.harnesses.push({ ...target, full, ignored, ...policy, logs, partitions: partitionNames(policy.selected, SHARD_COUNT) });
  }
  const payload = new Set(plan.harnesses.map(h => h.executable));
  const runtimeNames = conptyRuntimeNames(c.root);
  for (const relative of ['src-tauri/target/debug', 'src-tauri/target/debug/deps']) {
    for (const entry of fs.readdirSync(path.join(c.root, relative), { withFileTypes: true })) {
      if (/\.dll$/i.test(entry.name) || runtimeNames.includes(entry.name)) {
        requireThat(entry.isFile() && !entry.isSymbolicLink(), 'runtime dependency is linked or not a file');
        payload.add(`${relative}/${entry.name}`);
      }
    }
  }
  for (const required of conptyRuntimePaths(c.root)) requireThat([...payload].some(p => p.toLowerCase() === required.toLowerCase()), `required ConPTY runtime missing: ${required}`);
  for (const relative of payload) {
    const source = relativeFile(c.root, relative), destination = path.join(bundle, relative);
    fs.mkdirSync(path.dirname(destination), { recursive: true }); fs.copyFileSync(source, destination);
    fs.chmodSync(destination, fs.statSync(source).mode & 0o777);
  }
  const metadata = ['doc.result.json', 'logs/doctests.log', ...plan.harnesses.flatMap(h => [h.logs.full, h.logs.ignored, h.logs.selected])];
  plan.files = [...payload, ...metadata].sort().map(relative => fileRecord(bundle, relative));
  requireThat(equal(walkFiles(bundle), plan.files.map(f => f.path)), 'unlisted file in compile bundle');
  plan.planHash = planDigest(plan); writeJson(path.join(bundle, 'plan.json'), plan);
  return plan;
}

export function verifyBundle(options = {}) {
  const c = context(options), bundle = bundleLocation(options, c.root), plan = readJson(path.join(bundle, 'plan.json'));
  sameBinding(plan, c);
  requireThat(plan.schema === 1 && plan.policy === POLICY && plan.shardCount === SHARD_COUNT && plan.planHash === planDigest(plan), 'plan hash/policy mismatch');
  requireThat(plan.artifactName === bundleArtifactName(c.sourceSha, c.runId, c.runAttempt), 'compiler artifact name binding mismatch');
  if (options.artifactName !== undefined) requireThat(options.artifactName === plan.artifactName, 'downloaded compiler artifact name binding mismatch');
  requireThat(plan.host?.jobQuerySucceeded === true && typeof plan.host.inJob === 'boolean', 'compile Job observation missing');
  requireThat(plan.host.elevationQuerySucceeded === true && typeof plan.host.elevated === 'boolean', 'compile elevation observation missing');
  if (options.inJob !== undefined) requireThat(typeof options.inJob === 'boolean' && options.inJob === plan.host.inJob, 'observed runner Job state differs from compilation');
  if (options.elevated !== undefined) requireThat(typeof options.elevated === 'boolean' && options.elevated === plan.host.elevated, 'observed runner elevation state differs from compilation');
  if (options.requireCheckoutPath) requireThat(c.root === plan.checkoutRoot, 'compiled checkout path binding mismatch');
  requireThat(typeof plan.compiler?.rustcVerbose === 'string' && /^rustc \S+/m.test(plan.compiler.rustcVerbose), 'compiler identity missing');
  requireThat(Array.isArray(plan.contentHashes) && new Set(plan.contentHashes.map(f => f.path)).size === BOUND_FILES.length && equal(plan.contentHashes.map(f => f.path), BOUND_FILES), 'source content hash binding incomplete');
  plan.contentHashes.forEach(file => verifyFile(c.root, file));
  assertHarnessIdentities(plan.harnesses);
  requireThat(Array.isArray(plan.files) && new Set(plan.files.map(f => f.path)).size === plan.files.length, 'duplicate/missing bundle file inventory');
  requireThat(equal(walkFiles(bundle), ['plan.json', ...plan.files.map(f => f.path)]), 'unlisted file in compiler artifact');
  const runtimePaths = conptyRuntimePaths(c.root);
  for (const file of plan.files) {
    requireThat(/^src-tauri\/target\/debug\/(?:deps\/)?[^/]+\.dll$/i.test(file.path) || plan.harnesses.some(h => h.executable === file.path) || runtimePaths.some(p => p.toLowerCase() === file.path.toLowerCase()) || /^logs\/[A-Za-z0-9_.-]+\.log$/.test(file.path) || file.path === 'doc.result.json', 'unexpected bundle file');
    verifyFile(bundle, file);
  }
  const required = ['doc.result.json', 'logs/doctests.log'];
  for (const h of plan.harnesses) {
    requireThat(/^src-tauri\/target\/debug\/deps\/[^/]+\.exe$/i.test(h.executable), 'invalid executable path');
    requireThat(JSON.stringify(h.logs) === JSON.stringify(logNames(h.identity.name)), 'invalid compile log paths');
    const full = parseLibtestListing(readFile(relativeFile(bundle, h.logs.full)).toString('utf8'));
    const ignored = parseLibtestListing(readFile(relativeFile(bundle, h.logs.ignored)).toString('utf8'));
    const selected = parseLibtestListing(readFile(relativeFile(bundle, h.logs.selected)).toString('utf8'));
    requireThat(JSON.stringify(full) === JSON.stringify(h.full) && equal(ignored.map(t => t.name), h.ignored) && equal(selected.map(t => t.name), h.selected), 'original raw compile inventory changed');
    requireThat([...ignored, ...selected].every(t => full.some(f => f.name === t.name && f.type === t.type)), 'compile inventory type changed');
    const expected = selection(full, h.ignored, h.identity.kind, plan.host.inJob, plan.host.elevated);
    requireThat(equal(expected.selected, h.selected) && equal(expected.excluded, h.excluded), 'compile selection policy changed');
    requireThat(Array.isArray(h.partitions) && h.partitions.length === SHARD_COUNT, 'missing shard partitions');
    validatePartition(h.selected, h.partitions);
    requireThat(JSON.stringify(h.partitions) === JSON.stringify(partitionNames(h.selected, SHARD_COUNT)), 'deterministic shard partition changed');
    required.push(h.executable, h.logs.full, h.logs.ignored, h.logs.selected);
  }
  for (const required of runtimePaths) requireThat(plan.files.some(f => f.path.toLowerCase() === required.toLowerCase()), 'ConPTY runtime binding missing');
  requireThat(required.every(p => plan.files.some(f => f.path === p)), 'bundle file hash inventory incomplete');
  requireThat(JSON.stringify(readJson(path.join(bundle, 'doc.result.json'))) === JSON.stringify(plan.doctests), 'compile doctest evidence changed');
  const doc = parseLibtestResult(readFile(path.join(bundle, 'logs/doctests.log')).toString('utf8'));
  requireThat(plan.doctests.command === 'cargo test --locked --doc' && plan.doctests.exitCode === 0 && plan.doctests.result.exitCode === 0 && doc.failed === 0 && doc.filteredOut === 0 && Object.entries(doc).every(([k, v]) => plan.doctests.result[k] === v), 'compile doctests failed or differ from log');
  return { plan, bundle, context: c };
}

// Stage the bound native harness, its dynamic libraries and the pinned ConPTY runtime.
export function stageVerifiedNativeHarness(bundle, files, executable, tempParent, runtimePaths) {
  requireThat(/^src-tauri\/target\/debug\/deps\/[^/]+\.exe$/i.test(executable), 'invalid native staging image');
  const runtime = new Set(runtimePaths.map(file => file.toLowerCase()));
  requireThat([...runtime].every(required => files.some(file => file.path.toLowerCase() === required)), "staged ConPTY runtime binding missing");
  const chosen = files.filter(file => file.path === executable || runtime.has(file.path.toLowerCase())
    || /^src-tauri\/target\/debug\/(?:deps\/)?[^/]+\.dll$/i.test(file.path));
  requireThat(chosen.filter(file => file.path === executable).length === 1
    && new Set(chosen.map(file => file.path.toLowerCase())).size === chosen.length, 'invalid staged payload inventory');
  chosen.forEach(file => verifyFile(bundle, file));
  const parent = fs.realpathSync(tempParent);
  requireThat(fs.statSync(parent).isDirectory(), 'invalid native staging parent');
  const stageRoot = fs.mkdtempSync(path.join(parent, 'verified-rust-native-'));
  const makeDir = directory => {
    if (directory === stageRoot || fs.existsSync(directory)) return;
    makeDir(path.dirname(directory));
    fs.mkdirSync(directory);
    directories.push(directory);
  };
  const directories = [], copied = [];
  const dispose = () => {
    for (const file of copied.reverse()) fs.unlinkSync(file);
    for (const directory of directories.reverse()) fs.rmdirSync(directory);
    fs.rmdirSync(stageRoot);
  };
  try {
    for (const file of chosen) {
      const destination = path.join(stageRoot, file.path);
      makeDir(path.dirname(destination));
      fs.copyFileSync(relativeFile(bundle, file.path), destination, fs.constants.COPYFILE_EXCL);
      copied.push(destination);
      verifyFile(stageRoot, file);
    }
    return { command: relativeFile(stageRoot, executable), dispose };
  } catch (error) {
    dispose();
    throw error;
  }
}

// The temporary area is selected from the runner's physical local fixed NTFS volumes,
// never by changing the desktop's requirements or accepting a network path.
export function stageHostedNativeHarness(plan, bundle, context, executable) {
  if (process.platform !== 'win32' || context.environment.GITHUB_ACTIONS !== 'true') return null;
  const tempParent = fs.realpathSync(os.tmpdir());
  const drive = path.parse(tempParent).root;
  requireThat(/^[A-Za-z]:\\$/.test(drive), 'native staging requires a local drive root');
  const result = invoke('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command',
    '$ErrorActionPreference="Stop"; $volume=@(Get-Volume -FilePath $env:CC_NATIVE_STAGE_PATH); if ($volume.Count -ne 1 -or $volume[0].DriveType -ne "Fixed" -or $volume[0].FileSystem -ne "NTFS") { exit 1 }'],
    context.root, { ...context.environment, CC_NATIVE_STAGE_PATH: tempParent });
  requireThat(result.exitCode === 0, 'native staging requires a verified fixed NTFS volume');
  return stageVerifiedNativeHarness(bundle, plan.files, executable, tempParent, conptyRuntimePaths(context.root));
}

export async function runShard(options = {}) {
  const budgetStarted = process.hrtime.bigint(), admittedAtMs = Date.now();
  const jobStartMs = options.jobStartMs ?? admittedAtMs, shardBudgetMs = options.shardTimeoutMs ?? SHARD_BUDGET_MS;
  requireThat(Number.isSafeInteger(jobStartMs) && jobStartMs > 0 && jobStartMs <= admittedAtMs, 'invalid first-step shard clock');
  requireThat(Number.isSafeInteger(shardBudgetMs) && shardBudgetMs > 0 && shardBudgetMs <= SHARD_BUDGET_MS, 'shared shard budget must not exceed twenty-five minutes');
  const remainingMs = () => Math.floor(shardBudgetMs - (admittedAtMs - jobStartMs) - Number(process.hrtime.bigint() - budgetStarted) / 1e6);
  if (options.timeoutMs !== undefined) requireThat(Number.isSafeInteger(options.timeoutMs) && options.timeoutMs > 0 && options.timeoutMs <= HARNESS_TIMEOUT_MS, 'execution deadline must not exceed twenty minutes');
  requireThat(Number.isInteger(options.index) && options.index >= 0 && options.index < SHARD_COUNT, 'invalid shard index');
  requireThat(typeof options.inJob === 'boolean', 'explicit successful runner Job observation required');
  requireThat(typeof options.elevated === 'boolean', 'explicit successful runner elevation observation required');
  requireThat(typeof options.artifactName === 'string', 'downloaded compiler artifact name required');
  const { plan, bundle, context: c } = verifyBundle({ ...options, requireCheckoutPath: true });
  const output = path.resolve(options.output ?? path.join(c.root, `src-tauri/target/ci-rust-shard-${options.index}`));
  fs.mkdirSync(path.join(output, 'logs'), { recursive: true });
  requireThat(!fs.existsSync(path.join(output, 'shard-result.json')), 'shard result already exists');
  const result = { schema: 1, policy: POLICY, sourceSha: c.sourceSha, runId: c.runId, runAttempt: c.runAttempt, artifactName: plan.artifactName, planHash: plan.planHash, index: options.index, shardCount: SHARD_COUNT, host: { jobQuerySucceeded: true, inJob: options.inJob, elevationQuerySucceeded: true, elevated: options.elevated }, completed: false, exitCode: 1, durationSeconds: 0, harnesses: [], error: null };
  const started = process.hrtime.bigint(); // Preserve the existing receipt timing origin after bundle verification.
  const resultPath = path.join(output, 'shard-result.json');
  function persistReceipt() {
    result.durationSeconds = Number(process.hrtime.bigint() - started) / 1e9;
    const temporary = resultPath + '.tmp'; writeJson(temporary, result); fs.renameSync(temporary, resultPath);
  }
  const timingPath = path.join(output, 'timing-observations.jsonl');
  fs.writeFileSync(timingPath, JSON.stringify({ schema: 1, timingSemantics: 'libtest-output-observation-not-per-test-duration', sourceSha: c.sourceSha, runId: c.runId, runAttempt: c.runAttempt, planHash: plan.planHash, index: options.index, jobStartMs, shardBudgetMs }) + '\n');
  function phase(value) {
    const { phase, identity, selected, name, status, slow, elapsedSeconds, durationSeconds } = value;
    fs.appendFileSync(timingPath, JSON.stringify({ phase, identity, selected, name, status, slow, elapsedSeconds, durationSeconds }) + '\n');
    options.onPhase?.(value);
  }
  persistReceipt(); // A later outer interruption retains an explicitly incomplete result.
  let stagedNative;
  try {
    // Restore only hashed runtime payload, at its original source-relative location.
    for (const file of plan.files.filter(f => f.path.startsWith('src-tauri/target/debug/'))) {
      const source = relativeFile(bundle, file.path), destination = path.join(c.root, file.path);
      fs.mkdirSync(path.dirname(destination), { recursive: true }); fs.copyFileSync(source, destination);
      fs.chmodSync(destination, fs.statSync(source).mode & 0o777); verifyFile(c.root, file);
    }
    // Every assigned list is admitted before this shard executes any test body.
    for (const h of plan.harnesses) {
      const names = h.partitions[options.index], executed = names.length > 0 || (h.full.length === 0 && options.index === 0);
      const receipt = { identity: h.identity, names, executed, durationSeconds: 0, logs: executed ? { selected: h.logs.selected, execution: h.logs.execution } : null, result: null };
      result.harnesses.push(receipt);
      if (!executed) continue;
      if (h.identity.kind === 'lib') stagedNative = stageHostedNativeHarness(plan, bundle, c, h.executable);
      const command = h.identity.kind === 'lib' && stagedNative ? stagedNative.command : relativeFile(c.root, h.executable);
      const rows = inventory(command, ['--exact', ...names], c, path.join(output, receipt.logs.selected));
      requireThat(equal(rows.map(t => t.name), names) && rows.every(t => h.full.some(f => f.name === t.name && f.type === t.type)), 'raw shard listing differs from exact assignment');
    }
    let failed = false;
    persistReceipt();
    for (const receipt of result.harnesses) {
      if (!receipt.executed) continue;
      const h = plan.harnesses.find(h => identity(h) === identity(receipt));
      const timeoutMs = Math.min(options.timeoutMs ?? HARNESS_TIMEOUT_MS, HARNESS_TIMEOUT_MS, remainingMs());
      requireThat(timeoutMs > 0, 'shared shard deadline exhausted before another harness');
      persistReceipt();
      phase({ phase: 'execute-start', index: options.index, identity: h.identity, selected: receipt.names.length, assignedNames: receipt.names, timeoutMs });
      const command = h.identity.kind === 'lib' && stagedNative ? stagedNative.command : relativeFile(c.root, h.executable);
      const invocation = await executeHarness(command, ['--exact', ...receipt.names], {
        root: c.testCwd, environment: c.environment, executionLog: path.join(output, receipt.logs.execution), assignedNames: receipt.names, timeoutMs,
        onProgress: progress => phase({ phase: 'execute-progress', index: options.index, identity: h.identity, ...progress }),
      });
      const normalizedOutput = invocation.output.replaceAll('\r\n', '\n');
      receipt.durationSeconds = invocation.durationSeconds;
      receipt.watchdog = { timeoutMs: invocation.timeoutMs, timedOut: invocation.timedOut, outputIncomplete: invocation.outputIncomplete, pendingNames: invocation.pendingNames };
      try {
        receipt.result = { exitCode: invocation.exitCode, ...parseLibtestResult(normalizedOutput) };
        aggregateHarness({ ...h, selected: receipt.names, ignored: h.ignored.filter(n => receipt.names.includes(n)) }, [{ index: options.index, names: receipt.names, listing: readFile(path.join(output, receipt.logs.selected)).toString('utf8'), output: normalizedOutput, result: receipt.result, durationSeconds: invocation.durationSeconds }], parseLibtestListing, parseLibtestResult);
      } catch (error) { receipt.error = String(error.message); failed = true; }
      if (invocation.error || invocation.exitCode !== 0) { receipt.error ??= invocation.error ?? `exit ${invocation.exitCode}`; failed = true; }
      persistReceipt();
      phase({ phase: 'execute-end', index: options.index, identity: h.identity, selected: receipt.names.length, durationSeconds: receipt.durationSeconds, result: receipt.result,
        slowNames: [...normalizedOutput.matchAll(/^test (.+) has been running for over 60 seconds$/gm)].map(m => m[1]), error: receipt.error ?? null, watchdog: receipt.watchdog,
        failureDiagnostics: shardFailureDiagnostics(invocation.output, receipt.names, receipt.logs.execution, invocation.outputIncomplete) });
      if (invocation.outputIncomplete) break;
    }
    result.completed = !failed; result.exitCode = failed ? 1 : 0;
  } catch (error) { result.error = String(error.message); }
  finally {
    try { stagedNative?.dispose(); } catch (error) {
      result.completed = false; result.exitCode = 1; result.error ??= String(error.message);
    }
  }
  persistReceipt();
  return result;
}

function walkFiles(directory, prefix = '') {
  const files = [];
  for (const entry of fs.readdirSync(directory, { withFileTypes: true })) {
    requireThat(!entry.isSymbolicLink(), 'linked artifact evidence');
    const relative = prefix + entry.name, filename = path.join(directory, entry.name);
    if (entry.isDirectory()) files.push(...walkFiles(filename, relative + '/'));
    else { requireThat(entry.isFile(), 'non-file artifact evidence'); files.push(relative); }
  }
  return files;
}
function findResults(directory) {
  const results = [];
  for (const entry of fs.readdirSync(directory, { withFileTypes: true })) {
    requireThat(!entry.isSymbolicLink(), 'linked shard evidence');
    const filename = path.join(directory, entry.name);
    if (entry.isDirectory()) results.push(...findResults(filename));
    else if (entry.isFile() && entry.name === 'shard-result.json') results.push(filename);
  }
  return results;
}
export function aggregateResults(options = {}) {
  const { plan, bundle, context: c } = verifyBundle(options);
  const shards = path.resolve(options.shards ?? path.join(c.root, 'src-tauri/target/ci-rust-shards'));
  const coverage = path.resolve(options.coverage ?? path.join(c.root, 'src-tauri/target/windows-native-coverage'));
  const receipts = findResults(shards).map(filename => ({ filename, result: readJson(filename) }));
  requireThat(new Set(receipts.map(r => r.result.index)).size === receipts.length, 'duplicate shard indices');
  requireThat(receipts.length === SHARD_COUNT && equal(receipts.map(r => r.result.index), Array.from({ length: SHARD_COUNT }, (_, i) => i)), 'missing shard indices');
  for (const { result } of receipts) {
    sameBinding(result, c);
    requireThat(result.schema === 1 && result.policy === POLICY && result.shardCount === SHARD_COUNT && result.planHash === plan.planHash && result.artifactName === plan.artifactName, 'shard compiler artifact/plan binding mismatch');
    requireThat(result.host?.jobQuerySucceeded === true && result.host.inJob === plan.host.inJob, 'shard Job observation differs from compilation');
    requireThat(result.host.elevationQuerySucceeded === true && result.host.elevated === plan.host.elevated, 'shard elevation observation differs from compilation');
    requireThat(result.completed === true && result.exitCode === 0, 'failed or incomplete shard');
    requireThat(Number.isFinite(result.durationSeconds) && result.durationSeconds >= 0, 'invalid shard duration');
    assertHarnessIdentities(result.harnesses);
  }
  const report = {
    schema: 1, policy: VALIDATION_POLICY, completed: true, sourceSha: c.sourceSha, runId: c.runId, runAttempt: c.runAttempt,
    host: plan.host, harnesses: [], doctests: plan.doctests,
    nativeJobSuite: { status: plan.host.inJob ? 'unverified' : 'executed', reason: plan.host.inJob ? 'external_job' : null, unverifiedNames: plan.host.inJob ? [...JOB_FREE_TESTS] : [] },
    nativeUnelevatedSuite: { status: plan.host.elevated ? 'unverified' : 'executed', reason: plan.host.elevated ? 'elevated_host' : null, unverifiedNames: plan.host.elevated ? [...UNELEVATED_TESTS] : [] },
    nativeAll: { status: 'unverified', reason: 'original_all_not_run' }, nativeAcceptanceProven: false,
    rustShardRun: {
      policy: POLICY, sourceSha: c.sourceSha, runId: c.runId, runAttempt: c.runAttempt, planHash: plan.planHash, artifactName: plan.artifactName, shardCount: SHARD_COUNT,
      compiler: plan.compiler, bundleFiles: plan.files,
      shards: receipts.map(({ result }) => ({ index: result.index, sourceSha: result.sourceSha, runId: result.runId, runAttempt: result.runAttempt, planHash: result.planHash, artifactName: result.artifactName, host: result.host, completed: result.completed, exitCode: result.exitCode, durationSeconds: result.durationSeconds, harnesses: result.harnesses.map(h => ({ identity: h.identity, names: h.names, executed: h.executed })) })).sort((a, b) => a.index - b.index),
    },
  };
  const mergedLogs = [];
  for (const h of plan.harnesses) {
    const slices = [];
    for (const { filename, result } of receipts.sort((a, b) => a.result.index - b.result.index)) {
      const receipt = result.harnesses.find(r => identity(r) === identity(h)), names = h.partitions[result.index];
      requireThat(equal(receipt.names, names), 'shard names differ from compiled partition');
      const execute = names.length > 0 || (h.full.length === 0 && result.index === 0);
      requireThat(receipt.executed === execute, 'empty shard execution policy changed');
      if (!execute) { requireThat(receipt.result === null && receipt.logs === null && receipt.durationSeconds === 0, 'skipped shard contains execution claims'); continue; }
      requireThat(JSON.stringify(receipt.logs) === JSON.stringify({ selected: h.logs.selected, execution: h.logs.execution }), 'shard raw log paths changed');
      const directory = path.dirname(filename);
      slices.push({ index: result.index, names: receipt.names, listing: readFile(relativeFile(directory, receipt.logs.selected)).toString('utf8'), output: readFile(relativeFile(directory, receipt.logs.execution)).toString('utf8').replaceAll('\r\n', '\n'), result: receipt.result, durationSeconds: receipt.durationSeconds });
    }
    const { execution, executable, partitions, ...merged } = aggregateHarness(h, slices, parseLibtestListing, parseLibtestResult);
    report.harnesses.push(merged); mergedLogs.push({ filename: h.logs.execution, content: execution });
  }
  validateNativeCoverage(report, c);
  fs.mkdirSync(path.join(coverage, 'logs'), { recursive: true });
  for (const h of plan.harnesses) for (const phase of ['full', 'ignored', 'selected']) fs.copyFileSync(relativeFile(bundle, h.logs[phase]), path.join(coverage, h.logs[phase]));
  fs.copyFileSync(path.join(bundle, 'logs/doctests.log'), path.join(coverage, 'logs/doctests.log'));
  for (const log of mergedLogs) fs.writeFileSync(path.join(coverage, log.filename), log.content);
  writeJson(path.join(coverage, REPORT_FILENAME), report);
  readNativeCoverageArtifact(coverage, c);
  return report;
}

function cliOptions(args) {
  const accepted = new Set(['root', 'cargo-json', 'bundle', 'in-job', 'elevated', 'doc-exit-code', 'output', 'index', 'artifact-name', 'shards', 'coverage', 'job-start-ms']);
  const options = {};
  for (let i = 0; i < args.length; i += 2) {
    const key = args[i]?.replace(/^--/, '');
    requireThat(args[i]?.startsWith('--') && accepted.has(key) && args[i + 1] !== undefined && !Object.hasOwn(options, key), 'invalid/duplicate CLI option');
    options[key] = args[i + 1];
  }
  if (options['in-job'] !== undefined) requireThat(['true', 'false'].includes(options['in-job']), '--in-job must be true or false');
  if (options.elevated !== undefined) requireThat(['true', 'false'].includes(options.elevated), '--elevated must be true or false');
  return Object.fromEntries(Object.entries(options).map(([key, value]) => [key.replace(/-([a-z])/g, (_, c) => c.toUpperCase()), ['in-job', 'elevated'].includes(key) ? value === 'true' : ['index', 'doc-exit-code', 'job-start-ms'].includes(key) ? Number(value) : value]));
}
if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    const [action, ...args] = process.argv.slice(2);
    if (action === 'artifact-name' && args.length === 3) console.log(bundleArtifactName(args[0], args[1], Number(args[2])));
    else if (action === 'shard-artifact-name' && args.length === 4) console.log(shardArtifactName(args[0], args[1], Number(args[2]), Number(args[3])));
    else {
      const options = cliOptions(args);
      let value;
      if (action === 'plan') value = createPlan(options);
      else if (action === 'run') value = await runShard({ ...options, onPhase: phase => console.log(JSON.stringify(phase)) });
      else if (action === 'aggregate') value = aggregateResults(options);
      else throw new Error('Expected artifact-name, shard-artifact-name, plan, run or aggregate');
      const metrics = { action, planHash: value.planHash ?? value.rustShardRun?.planHash, artifactName: value.artifactName ?? value.rustShardRun?.artifactName,
        sourceSha: value.sourceSha, runId: value.runId, runAttempt: value.runAttempt,
        completed: value.completed, exitCode: value.exitCode, durationSeconds: value.durationSeconds,
        bundleBytes: value.files?.reduce((sum, file) => sum + file.bytes, 0),
        harnesses: value.harnesses?.map(h => ({ identity: h.identity, full: h.full?.length, selected: h.selected?.length ?? h.names?.length, result: h.result, durationSeconds: h.durationSeconds,
          shards: h.shards?.map(s => ({ index: s.index, selected: s.names.length, durationSeconds: s.durationSeconds, result: s.result })) })),
        doctests: value.doctests, nativeJobSuite: value.nativeJobSuite, nativeUnelevatedSuite: value.nativeUnelevatedSuite };
      console.log(JSON.stringify(metrics));
      if (process.env.GITHUB_STEP_SUMMARY) fs.appendFileSync(process.env.GITHUB_STEP_SUMMARY, `Rust ${action}: exact source ${value.sourceSha}, run ${value.runId}, attempt ${value.runAttempt}.\n\n\`\`\`json\n${JSON.stringify(metrics, null, 2)}\n\`\`\`\n`);
      if (action === 'run' && !value.completed) process.exitCode = 1;
    }
  } catch (error) { console.error(String(error.message)); process.exitCode = 1; }
}
