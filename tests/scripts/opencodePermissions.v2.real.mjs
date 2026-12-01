// Explicit compatibility check against an installed OpenCode v2 binary.
// Usage: node tests/scripts/opencodePermissions.v2.real.mjs <exe> <scratch-directory>
// Only talks to a new loopback server with synthetic requests. No agents or tools run.
import assert from 'node:assert/strict'
import fs from 'node:fs'
import path from 'node:path'
import { randomUUID } from 'node:crypto'
import { execFileSync, spawn } from 'node:child_process'
import { setTimeout as delay } from 'node:timers/promises'

const [exe, scratch] = process.argv.slice(2)
assert(exe && path.isAbsolute(exe), 'An explicit OpenCode executable is required')
assert(scratch && path.isAbsolute(scratch), 'An explicit scratch directory is required')
const root = fs.mkdtempSync(path.join(fs.realpathSync(scratch), 'ccdesk-opencode2-'))
const env = {}
for (const key of ['PATH', 'SystemRoot', 'WINDIR', 'ComSpec', 'PATHEXT']) {
  if (process.env[key]) env[key] = process.env[key]
}
for (const key of ['HOME', 'USERPROFILE', 'APPDATA', 'LOCALAPPDATA', 'XDG_CONFIG_HOME',
  'XDG_DATA_HOME', 'XDG_CACHE_HOME', 'XDG_STATE_HOME', 'XDG_RUNTIME_DIR', 'TEMP', 'TMP']) {
  env[key] = path.join(root, key)
  fs.mkdirSync(env[key])
}
const password = randomUUID()
Object.assign(env, {
  OPENCODE_DISABLE_AUTOUPDATE: 'true',
  OPENCODE_DISABLE_MODELS_FETCH: 'true',
  OPENCODE_DISABLE_DEFAULT_PLUGINS: 'true',
  OPENCODE_DISABLE_EXTERNAL_SKILLS: 'true',
  OPENCODE_DISABLE_PROJECT_CONFIG: 'true',
  OPENCODE_PURE: 'true',
  OPENCODE_PASSWORD: password,
  OPENCODE_SERVER_USERNAME: 'opencode',
  OPENCODE_SERVER_PASSWORD: password,
})
const version = execFileSync(exe, ['--version'], { cwd: root, env, timeout: 5000, windowsHide: true, encoding: 'utf8' }).trim()
assert.match(version, /^(?:opencode v)?2\.\d+\.\d+$/, 'Expected an OpenCode v2 build')

const processExit = Symbol('not-exited')
let exit = processExit
const server = spawn(exe, ['serve', '--hostname', '127.0.0.1', '--port', '0'], {
  cwd: root, env, windowsHide: true, stdio: ['ignore', 'pipe', 'ignore'],
})
let stdout = '', origin
server.stdout.on('data', chunk => {
  if (origin) return
  stdout = (stdout + chunk).slice(-2048)
  const port = Number(stdout.match(/(?:^|\r?\n)server listening on http:\/\/127\.0\.0\.1:(\d+)\r?\n/)?.[1])
  if (Number.isInteger(port) && port >= 1 && port <= 65535) origin = 'http://127.0.0.1:' + port
})
const closed = new Promise(resolve => server.once('close', code => { exit = code; resolve() }))
server.once('error', error => { exit = error.code })

async function request(route, { method = 'GET', data, timeout = 2500, authenticated = true } = {}) {
  const response = await fetch(origin + route, {
    method,
    redirect: 'error',
    signal: AbortSignal.timeout(timeout),
    headers: {
      ...(authenticated ? { Authorization: 'Basic ' + Buffer.from('opencode:' + password).toString('base64') } : {}),
      'Content-Type': 'application/json',
      Accept: 'application/json',
    },
    body: data === undefined ? undefined : JSON.stringify(data),
  })
  const json = response.headers.get('content-type')?.includes('json')
  return { status: response.status, json, body: json ? await response.json() : undefined }
}

try {
  let ready = false
  for (let attempt = 0; attempt < 65 && exit === processExit; attempt++) {
    const result = origin && await request('/api/info', { timeout: 800 }).catch(() => null)
    if (result?.status === 200 && result.json) { ready = true; break }
    await delay(150)
  }
  assert(ready, 'OpenCode v2 did not return JSON readiness')
  const action = 'ccdesk.fixture'
  async function create() {
    const result = await request('/api/session', {
      method: 'POST',
      data: { title: 'Synthetic approval fixture', location: { directory: root }, permissions: [{ action, resource: '*', effect: 'ask' }] },
    })
    assert.equal(result.status, 200, 'could not create a synthetic session')
    const id = result.body?.data?.id
    assert.match(id ?? '', /^ses_[A-Za-z0-9_]+$/)
    return id
  }
  const a = await create(), b = await create()
  assert.notEqual(a, b)
  const listed = execFileSync(exe, ['session', 'list', '--server', origin, '--format', 'json'], {
    cwd: root, env, timeout: 6000, windowsHide: true, encoding: 'utf8',
  })
  const sessions = JSON.parse(listed)
  assert(Array.isArray(sessions))
  const ids = new Set(sessions.map(row => row.id))
  assert.deepEqual(ids, new Set([a, b]), 'native client sees exactly the two fixtures on its explicitly selected server')
  const endpoint = session => '/api/session/' + session + '/permission'
  const outstanding = []
  function ask(session, resource, messageID = 'msg_fixture_batch') {
    const pending = request(endpoint(session), {
      method: 'POST', timeout: 10000, data: {
        action, resources: [resource], save: [resource],
        source: { type: 'tool', messageID, id: 'fixture_' + randomUUID() },
      },
    }).catch(() => null)
    outstanding.push(pending)
    return pending
  }
  async function list(session) {
    const result = await request(endpoint(session))
    assert.equal(result.status, 200)
    const rows = result.body?.data
    assert(Array.isArray(rows))
    return rows
  }
  async function expectCount(session, count) {
    for (let attempt = 0; attempt < 35; attempt++) {
      const rows = await list(session)
      if (rows.length === count) return rows
      await delay(80)
    }
    assert.fail('Expected ' + count + ' pending requests')
  }
  const decide = (session, id, decision) => request(endpoint(session) + '/' + id + '/reply', {
    method: 'POST', data: { decision },
  })
  ask(a, 'unused')
  await expectCount(a, 1)
  const one = ask(a, 'repeatable')
  ask(b, 'other')
  const pa = await expectCount(a, 2), pb = await expectCount(b, 1)
  assert.equal((await request(endpoint(a), { authenticated: false })).status, 401, 'session approvals require authentication')
  const accepted = pa.find(row => row.resources?.includes('repeatable'))
  const other = pa.find(row => row.resources?.includes('unused'))
  assert(accepted && other && accepted.id !== other.id)
  assert.equal((await request(endpoint(a) + '/' + accepted.id)).status, 200)
  assert.equal((await request(endpoint(b) + '/' + accepted.id)).status, 404, 'request must belong to the exact session')
  const nativeRead = session => JSON.parse(execFileSync(exe, ['api', '--server', origin, 'GET', endpoint(session)], {
    cwd: root, env, timeout: 6000, windowsHide: true, encoding: 'utf8',
  })).data
  assert.deepEqual(new Set(nativeRead(a).map(row => row.id)), new Set([accepted.id, other.id]),
    'the disconnected native client reconciles outstanding decisions from the exact session')
  assert.equal((await decide(b, accepted.id, 'once')).status, 404,
    'the original request cannot be approved through another session')
  assert.equal((await expectCount(a, 2)).length, 2, 'wrong-session reply must leave the exact session unchanged')
  assert.equal((await decide(a, accepted.id, 'once')).status, 204)
  assert.equal((await decide(a, accepted.id, 'once')).status, 404, 'a settled decision cannot be replayed')
  assert.deepEqual(nativeRead(a).map(row => row.id), [other.id], 'native client re-read drops the settled request only')
  const creation = await one
  assert.equal(creation?.body?.data?.effect, 'ask', 'creation describes the initial rule, not the later decision')
  assert.equal(creation?.body?.data?.id, accepted.id)
  assert.equal((await expectCount(a, 1))[0].id, other.id)
  assert.equal((await expectCount(b, 1))[0].id, pb[0].id)
  ask(a, 'repeatable')
  const repeated = (await expectCount(a, 2)).find(row => row.resources?.includes('repeatable'))
  assert(repeated && repeated.id !== accepted.id, 'allow once must not authorize the next matching request')
  ask(a, 'separate-message', 'msg_fixture_distinct')
  const separate = (await expectCount(a, 3)).find(row => row.resources?.includes('separate-message'))
  assert(separate && separate.source?.messageID === 'msg_fixture_distinct')
  assert.equal((await decide(a, other.id, 'reject')).status, 204)
  assert.equal((await expectCount(a, 1))[0].id, separate.id, 'reject cancels same-message siblings only')
  assert.equal((await expectCount(b, 1))[0].id, pb[0].id)
  assert.equal((await decide(a, separate.id, 'reject')).status, 204)
  await expectCount(a, 0)
  assert.equal((await decide(b, pb[0].id, 'reject')).status, 204)
  await expectCount(b, 0)
  await Promise.all(outstanding)
  console.log(JSON.stringify({ version, nativeClientSameServer: true, exactSessionBinding: true, noDecisionReplay: true,
    nativeRefreshDropsSettledOnly: true, onceDoesNotPersist: true,
    rejectCancelsSameMessageBatch: true, unrelatedMessagesUnaffected: true, otherSessionUnaffected: true }))
} finally {
  if (exit === processExit) server.kill()
  await Promise.race([closed, delay(1500)])
}
