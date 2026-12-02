import { readFileSync } from 'node:fs'
import { expect, it } from 'vitest'

it('distinguishes an unavailable source from a changing source in fixed desktop diagnostics', () => {
  const owner = readFileSync('src-tauri/src/remote_native_observer_catalogue_owner.rs', 'utf8')
  const start = owner.indexOf("let status = match rows")
  const end = owner.indexOf("let pause = if let Some", start)
  expect(start >= 0 && end > start).toBe(true)
  const source = owner.slice(start, end)
  expect(source).toMatch(/"REMOTE_CATALOGUE_SOURCE_UNAVAILABLE"\s*=>\s*"source_unavailable"/)
  expect(source).toMatch(/"REMOTE_CATALOGUE_SOURCE_CHANGED"\s*=>\s*"source_changed"/)
  expect(source).toMatch(/_\s*=>\s*"source_failed"/)
  expect(source).toMatch(/"desktop_cache outcome=\{\} elapsed_ms=\{\}",\s*status,\s*observed\.elapsed\(\)\.as_millis\(\)/)
})

it('serves one prepared workbench revision without reading source data in the request', () => {
  const owner = readFileSync('src-tauri/src/remote_native_observer_catalogue_owner.rs', 'utf8')
  const request = owner.slice(owner.indexOf('    async fn serve_workbench<S>'), owner.indexOf('    async fn serve_projects<S>'))
  const reconcile = owner.slice(owner.indexOf('    async fn reconcile_catalogue('), owner.indexOf('    fn next_inventory_epoch('))
  expect(request).not.toMatch(/CATALOGUE_SCAN_SLOT|prepare_owner_catalogues|build_owner_workspace_display/)
  expect(request).toContain('project_snapshot.set(stamp)')
  expect(request).toContain('served_snapshot.get() != Some(&stamp)')
  expect(request).toMatch(/prepared\s*\.rows\(mode\)/)
  expect(reconcile.match(/prepare_owner_catalogues\(/g)).toHaveLength(1)
  expect(reconcile).toMatch(/read_mode\(ListMode::Sessions\)[\s\S]*read_mode\(ListMode::Archived\)[\s\S]*build_owner_workspace_display/)
})

it('retries one visible verified ordinary catalogue when the default network becomes usable', () => {
  const main = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
  const manifest = readFileSync('android-client/AndroidManifest.xml', 'utf8')
  const start = main.indexOf('    private void observeDefaultNetwork()')
  const end = main.indexOf('    @Override protected void onStart()', start)
  const route = main.slice(start, end)
  expect(manifest).toContain('android.permission.ACCESS_NETWORK_STATE')
  expect(route).toMatch(/NET_CAPABILITY_VALIDATED[\s\S]*removeCallbacks\(retryAfterNetworkChange\)[\s\S]*postDelayed\(retryAfterNetworkChange, NETWORK_SETTLE_MS\)/)
  expect(route).toContain('registerDefaultNetworkCallback(callback, sessionRetryHandler)')
  expect(route).toContain('unregisterNetworkCallback(callback)')
  expect(route).toMatch(/!showingSessions[\s\S]*transcriptDesktop != null[\s\S]*!canUseDesktop\(row\)[\s\S]*state == DesktopBackend.State.DISCONNECTED[\s\S]*state == DesktopBackend.State.UNAVAILABLE[\s\S]*readOrdinaryAutomatically\(row\);\s*return;/)
  expect(route).not.toMatch(/loadManagement|loadArchived|archiveManaged|renameManaged/)
  expect(main).toMatch(/void onStop\(\) \{\s*projectionForeground = false;\s*stopObservingDefaultNetwork\(\);/)
})

it('retries background admission contention only, without reviving failed snapshots', () => {
  const owner = readFileSync('src-tauri/src/remote_native_observer_catalogue_owner.rs', 'utf8')
  const registry = readFileSync('src-tauri/src/cli/native_projection/registry.rs', 'utf8')
  const start = owner.indexOf('let status = match rows')
  const route = owner.slice(start, owner.indexOf('fn next_inventory_epoch(', start))
  expect(registry).toMatch(/if background\.is_some\(\)\s*\{\s*"SOURCE_BACKGROUND_BUSY"\s*\}\s*else\s*\{\s*"SOURCE_BUSY"/)
  expect(route).toMatch(/Err\(error\) => \{\s*snapshot\.discard\(\);/)
  expect(route).toMatch(/"SOURCE_BACKGROUND_BUSY"\s*=>\s*"background_busy"/)
  expect(route).toMatch(/if status == "background_busy"\s*\{\s*CATALOGUE_BACKGROUND_BUSY_RETRY\s*\}\s*else\s*\{\s*CATALOGUE_SCAN_INTERVAL/)
  expect(route).toContain('result.ok().flatten().unwrap_or(CATALOGUE_SCAN_INTERVAL)')
})

// Same project bytes can be served to an authorized reader without re-encoding.
it('prepares the bounded project frame with the desktop catalogue, not during overview reads', () => {
  const owner = readFileSync('src-tauri/src/remote_native_observer_catalogue_owner.rs', 'utf8')
  const wire = readFileSync('remote/crates/security/src/workbench_channel.rs', 'utf8')
  const request = owner.slice(owner.indexOf('    async fn serve_workbench<S>'), owner.indexOf('    async fn serve_projects<S>'))
  const reconcile = owner.slice(owner.indexOf('    async fn reconcile_catalogue('), owner.indexOf('    fn next_inventory_epoch('))
  const serve = wire.slice(wire.indexOf('pub async fn serve'), wire.indexOf('pub async fn fetch_verified'))
  expect(reconcile).toMatch(/build_owner_workspace_display[\s\S]*PreparedProjects::encode/)
  expect(request).toContain('prepared.projects.clone()?')
  expect(request).not.toContain('PreparedProjects::encode')
  expect(serve).not.toContain('encode_project_snapshot')
  expect(serve).toMatch(/require_current\(end, &mut cancel, current\(pair\)\)\.await\?;\s*bounded\(\s*end,\s*&mut cancel,\s*send\(&mut channel\._io, projects\.as_bytes\(\)\),?\s*\)/)
})

it('normalizes each stored Claude archive path once without skipping individual claims', () => {
  const source = readFileSync('src-tauri/src/cli/native_projection/catalogue_history_source.rs', 'utf8')
  const from = source.indexOf('        for (path, values) in stored {')
  const to = source.indexOf('        for claims in markers.values_mut()', from)
  expect(from >= 0 && to > from).toBe(true)
  const loop = source.slice(from, to)
  expect(loop).toMatch(/for \(path, values\) in stored \{\s*let reuse_storage = values\.len\(\) > 1;\s*let mut storage = None;\s*for value in values/)
  expect(loop).toMatch(/get_or_insert_with\(\|\| crate::store::normalize_path_str\(&path\)\)/)
  expect(loop).toMatch(/total > 65_536 \|\| bytes > 8 \* 1024 \* 1024/)
  expect(loop).toContain('!is_opencode_archive_marker(marker)')
})

it('bounds remote archive lock retries to the owner read lifetime', () => {
  const owner = readFileSync('src-tauri/src/remote_native_observer_catalogue_owner.rs', 'utf8')
  const service = readFileSync('src-tauri/src/cli/native_projection/service.rs', 'utf8')
  const store = readFileSync('src-tauri/src/store.rs', 'utf8')
  expect(owner).toMatch(/let lock_cancelled\s*=\s*\|\|\s*cancel\.is_cancelled\(\)\s*\|\|\s*security::owner_clock::Instant::now\(\)\s*>=\s*end;/)
  expect(service).toContain('read_projects_state_locked_while')
  expect(store).toMatch(/while[\s\S]*if cancelled\(\) \{[\s\S]*try_lock_shared\(\)/)
})

it('does not scan the remote reference table while confirming a history page', () => {
  const transport = readFileSync('src-tauri/src/cli/native_management_transport.rs', 'utf8')
  const start = transport.indexOf('    fn resolve_at(')
  const stop = transport.indexOf('    fn existing(', start)
  expect(start >= 0 && stop > start).toBe(true)
  const resolve = transport.slice(start, stop)
  expect(resolve).toContain('by_reference.get(&reference)')
  expect(resolve).toContain('by_locator.get(&locator)')
  expect(resolve).not.toMatch(/\.iter\(|\.filter\(/)
})

it('validates compact dialogue without serializing and reparsing the message frame', () => {
  const source = readFileSync('android-client/src/cn/ccdesk/android/NativeDesktopBackend.java', 'utf8')
  const from = source.indexOf('    private static DialogueSnapshot parseDialogue(')
  const end = source.indexOf('    void readHistory(', from)
  expect(from >= 0 && end > from).toBe(true)
  const parse = source.slice(from, end)
  expect(parse).not.toContain('wire.toString()')
  expect(parse).toContain('parseHistoryMessages(rows, (boolean) more)')
  expect(parse).toContain('rows.length() > HISTORY_PAGE_SIZE')
  expect(parse).toContain('.length > 4096')
})

it('paginates the remote conversation only after filtering and validating exact message identities', () => {
  const registry = readFileSync('src-tauri/src/cli/native_projection/registry.rs', 'utf8')
  const service = readFileSync('src-tauri/src/cli/native_projection/service.rs', 'utf8')
  expect(service).toContain('read_workbench_messages(&owner(caller), &request, &before.1)?')
  expect(registry).toMatch(/retain_workbench_messages\(&mut items, native_id, verified_key\)\?;[\s\S]*?history_page\(&snapshot, request\)/)
  expect(registry).toMatch(/fn retain_workbench_messages\([\s\S]*?items\.iter\(\)\.any\([\s\S]*?native_session_id == native_id && session_key == verified_key[\s\S]*?items\.retain\(/)
})

it('checks bounded workbench display strings without cloning each title or alias', () => {
  const security = 'remote/crates/security/src/'
  const workbench = readFileSync(security + 'workbench_channel.rs', 'utf8')
  const validate = workbench.slice(workbench.indexOf('fn valid_sessions('), workbench.indexOf('pub struct PreparedProjects'))
  expect(validate).toContain('valid_display_fields(mode, row.lifecycle, &row.title)')
  expect(validate).toContain('row.provider.is_some() && ProjectDisplayAlias::is_valid(label)')
  expect(validate).not.toMatch(/title\.clone\(\)|from_explicit/)
  const catalogue = readFileSync(security + 'session_catalogue.rs', 'utf8')
  expect(catalogue).toContain('valid_display_fields(mode, row.lifecycle, &row.title)')
})


it('keeps derived Claude titles within the fully authorized workbench route', () => {
  const owner = readFileSync('src-tauri/src/remote_native_observer_catalogue_owner.rs', 'utf8')
  const reconcile = owner.slice(owner.indexOf('async fn reconcile_catalogue('), owner.indexOf('fn next_inventory_epoch('))
  expect(reconcile).toMatch(/let full_phone\s*=\s*matches!\(owner\.purpose, RoutePurpose::Workbench\)\s*&& owner\.device\.full_access_recorded;/)
  expect(reconcile).toMatch(/\.prepare_owner_catalogues\(\s*caller,\s*portfolio,\s*epoch,\s*&current,\s*&cancelled,\s*full_phone,?\s*\)/)
  const runtime = readFileSync('src-tauri/src/cli/native_runtime.rs', 'utf8')
  const prepare = runtime.slice(runtime.indexOf('fn prepare_owner_catalogues('), runtime.indexOf('fn read_owner_catalogue_rows('))
  expect(prepare).toMatch(/fn prepare_owner_catalogues\([\s\S]*?full_phone: bool,/)
  expect(prepare).toMatch(/self\.read_owner_catalogue_rows\(\s*caller,\s*retained,\s*epoch,\s*&check,\s*Some\(cancelled\),\s*full_phone,?\s*\)/)
})
