import { readFileSync } from 'node:fs'
import { describe, it, expect } from 'vitest'

const activity = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
const home = readFileSync('android-client/src/cn/ccdesk/android/RemoteHomeView.java', 'utf8')
const catalogueProgress = readFileSync('android-client/src/cn/ccdesk/android/SharedCatalogueProgress.java', 'utf8')
const onStart = activity.slice(activity.indexOf('protected void onStart()'), activity.indexOf('protected void onStop()'))
describe('Android paired desktop list wiring', () => {
  it('AndroidDesktopList_KeepsIndexedRowsWhenLocalVerificationIsPending_001', () => {
    expect(activity).toContain('List<DesktopBackend.Desktop> rows = store.read();')
    expect(activity).not.toContain('rows.removeIf(')
    expect(activity).toMatch(/if \(!canUseDesktop\(desktop\)\) \{[^}]*return true;\s*\}/)
    expect(activity).toMatch(/menu\.getMenu\(\)\.add\("改别名"\)/)
  })
  it('AndroidDesktopList_GatesBulkAndScopedRefreshOnVerification_002', () => {
    expect(activity).toContain('rows.stream().anyMatch(this::canRefreshRow)')
    expect(activity).toContain('if (canUseDesktop(desktop) && canRefresh(backend.state(desktop))) backend.loadShares(desktop, identities);')
    expect(activity).toContain('return backend != null && backend.verified(desktop);')
  })
  it('AndroidHome_SeparatesDevicePairingFromSessionActions_003', () => {
    expect(home).toContain('tab(nav, "设备", MobileLineIcon.Mark.DEVICE, !sessions && !settings && !projects, devices);')
    expect(home).toContain('tab(nav, "工作台", MobileLineIcon.Mark.WORKBENCH, sessions, openSessions);')
    expect(activity).toMatch(/else if \(showingSessions\) \{[\s\S]*?renderSessions\(rows, scope, restore\)/)
    expect(activity).toContain('else renderDevices(rows);')
    expect(activity).toMatch(/"去配对电脑", true, \(\) -> navigateHome\(false\)/)
    expect(activity).toContain('controller ? "请求控制" : "查看快照"')
    expect(activity).toContain('return desktop.name.equals("电脑 " + desktop.hostId.substring(0, 8))')
    expect(activity).not.toContain('name + " · " + row.hostId')
  })
  it('AndroidDesktopList_AutomaticallyLoadsOnlyVerifiedOrdinarySessions_004', () => {
    expect(onStart).toContain('reconcileOrdinaryCatalogue();')
    expect(activity).toMatch(/private void updateConnectionViews\(\) \{\s+reconcileOrdinaryCatalogue\(\)/)
    expect(activity).toMatch(/finishEnrollment\(epoch, PairingNotice.SAVED\);\s+reconcileOrdinaryCatalogue\(\)/)
    const initial = activity.slice(activity.indexOf('private void reconcileOrdinaryCatalogue('),
      activity.indexOf('private void retryOrdinarySessionsWhileForeground('))
    expect(initial).toContain('if (!active || !projectionForeground || backend == null || controlPanel != null) return;')
    expect(initial).toMatch(/canUseDesktop\(row\) && canAutomaticallyReadCatalogue\(row\)\s+&& backend\.state\(row\) == DesktopBackend\.State\.DISCONNECTED\s+&& initialSessionLoads\.add\(row\.localId\)\) readOrdinaryAutomatically\(row\);/)
    expect(initial).not.toMatch(/loadArchived|loadManagement|requestControl/)
  })
  it('AndroidDesktopList_RetriesUnavailableOrdinaryCatalogueOnlyWhileForeground_005', () => {
    expect(activity).toContain('ORDINARY_RETRY_MS = 5 * 60_000L')
    expect(activity).toContain('sessionRetryHandler.postDelayed(retryOrdinarySessions, ORDINARY_RETRY_MS)')
    expect(activity).toMatch(/onStop\(\) \{[^}]*sessionRetryHandler.removeCallbacks\(retryOrdinarySessions\)/)
    const periodic = activity.slice(activity.indexOf('private void retryOrdinarySessionsWhileForeground('),
      activity.indexOf('private void schedulePreparingCatalogueRetry('))
    expect(periodic).toContain('if (!active || !projectionForeground) return;')
    expect(periodic).toMatch(/if \(!canUseDesktop\(row\) \|\| !canAutomaticallyReadCatalogue\(row\)\s+\|\| !initialSessionLoads\.contains\(row\.localId\)\) continue;/)
    expect(periodic).toMatch(/state == DesktopBackend\.State\.DISCONNECTED\s*\|\| state == DesktopBackend\.State\.UNAVAILABLE\) readOrdinaryAutomatically\(row\)/)
  })
  it('AndroidDesktopList_RestoringIsNotFirstUse_006', () => {
    expect(activity).toMatch(/else if \(restoringDevices && rows\.isEmpty\(\)\) \{[^}]*正在恢复设备[^}]*\} else if \(rows\.isEmpty\(\)\)/)
    const restore = activity.slice(activity.indexOf('private void restoreInitialDevices()'), activity.indexOf('public void onConfigurationChanged('))
    expect(restore).toMatch(/rows = ordinaryReadOrder\(\);[\s\S]*initialRestorePending = false;\s*restoringDevices = true;\s*backend\.restore\(rows, identities, \(\) -> \{[^}]*restoringDevices = false;[^}]*render\(\);/)
    expect(activity).toContain('editDesktopAlias(desktop, name)')
  })
})

it('AndroidDeviceHome_PutsSavedComputersFirstAndMovesSetupIntoADisclosure', () => {
  const devices = activity.slice(activity.indexOf('private void renderDevices('), activity.indexOf('private void showPairingOptions('))
  expect(devices.indexOf('for (DesktopBackend.Desktop row : rows)')).toBeLessThan(devices.indexOf('this::showPairingOptions'))
  expect(devices).toContain('showDeviceSettings(')
  expect(devices).toContain('new PopupMenu(this, anchor)')
  expect(devices).toContain('editDesktopAlias(desktop, name)')
  expect(devices).toContain('canUseDesktop(desktop) && backend.state(desktop) != DesktopBackend.State.REVOKED')
})

it('AndroidDesktopList_RetriesPreparingOnAForegroundOnlyBoundedReadPath', () => {
  expect(activity).toMatch(/updateConnectionViews\(\) \{\s*reconcileOrdinaryCatalogue\(\)/)
  expect(onStart).toContain('reconcileOrdinaryCatalogue();')
  expect(activity).toMatch(/onStop\(\) \{[^}]*removeCallbacks\(retryPreparingCatalogues\)/)
  const retry = activity.slice(activity.indexOf('private void retryPreparingCataloguesWhileForeground('), activity.indexOf('private void refreshDesktop('))
  expect(retry).toContain('if (!active || !projectionForeground || backend == null || controlPanel != null) return;')
  expect(retry).toContain('if (!canUseDesktop(row) || !canAutomaticallyReadCatalogue(row)) continue;')
  expect(retry).toMatch(/if \(!SharedCatalogueProgress\.mayRetryAutomatically\(\s*backend\.state\(row\) == DesktopBackend\.State\.CATALOGUE_PREPARING,\s*backend\.ordinaryCatalogueReadFailed\(row\), attempts\)\) continue;/)
  expect(catalogueProgress).toMatch(/FAST_RETRY_LIMIT = 6;/)
  expect(catalogueProgress).toContain('return attempts < FAST_RETRY_LIMIT && (preparing || ordinaryFailure);')
  expect(retry).toContain('preparingRetries.put(row.localId, attempts + 1);')
  expect(retry).toContain('readOrdinaryAutomatically(row);')
  expect(retry).not.toMatch(/loadArchived|loadManagement|requestControl/)
})

it('carries the foreground epoch into a native ordinary read with no archive, management or pending action', () => {
  const backend = readFileSync('android-client/src/cn/ccdesk/android/NativeDesktopBackend.java', 'utf8')
  const auto = activity.slice(activity.indexOf('private void readOrdinaryAutomatically('), activity.indexOf('private void refreshDesktop('))
  expect(auto).toMatch(/long epoch = catalogueForegroundEpoch;\s*backend\.loadOrdinaryAutomatically\(desktop, identities, \(\) -> epoch == catalogueForegroundEpoch\);/)
  expect(backend).toMatch(/void loadOrdinaryAutomatically\([^}]*loadShares\(desktop, keys, false, false, null, null, null, epoch, null, true\);/)
  expect(backend).toMatch(/if \(!foreground\.getAsBoolean\(\) \|\| paired\.get\(desktop\.localId\) != c \|\| !verified\(desktop\)\s*\|\| c\.archiveCatalogue \|\| c\.readingProjects\) return;/)
})

it('limits automatic catalogue reads to the selected desktop and starts newly visible reads on selection', () => {
  const gate = activity.slice(activity.indexOf('private boolean canAutomaticallyReadCatalogue('),
    activity.indexOf('private List<DesktopBackend.Desktop> ordinaryReadOrder()'))
  expect(gate).toContain('if (selected != null && !selected.equals(desktop.localId)) return false;')
  const select = activity.slice(activity.indexOf('private void select(UUID localId)'),
    activity.indexOf('private String displayName('))
  expect(select).toMatch(/selected = localId;[\s\S]*?reconcileOrdinaryCatalogue\(\);/)
})

it('AndroidDesktopList_ReconcilesInitialAndRetryFromOneIndexRead', () => {
  const reconcile = activity.slice(activity.indexOf('private void reconcileOrdinaryCatalogue('),
    activity.indexOf('private void loadInitialOrdinarySessions('))
  expect(reconcile).toContain('List<DesktopBackend.Desktop> rows = ordinaryReadOrder();')
  expect(reconcile).toContain('loadInitialOrdinarySessions(rows);')
  expect(reconcile).toContain('schedulePreparingCatalogueRetry(rows);')
  expect(reconcile.match(/ordinaryReadOrder\(\)/g)).toHaveLength(1)
  expect(reconcile).not.toContain('store.read()')
  const schedule = activity.slice(activity.indexOf('private void schedulePreparingCatalogueRetry('),
    activity.indexOf('private void retryPreparingCataloguesWhileForeground('))
  expect(schedule).toContain('for (DesktopBackend.Desktop row : rows)')
  expect(schedule).not.toContain('store.read()')
})
