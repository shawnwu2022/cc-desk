import { readFileSync } from 'node:fs'
import { expect, it } from 'vitest'

const source = (name: string) => readFileSync(`android-client/src/cn/ccdesk/android/${name}.java`, 'utf8')
const backend = source('NativeDesktopBackend')
const journal = source('PairingRecoveryJournal')
const activity = source('MainActivity')

it('AndroidPairing_StagesBeforeNativeAndPublishesOnlyAfterDurableIndex_001', () => {
  expect(backend).toMatch(/recovery\.stage\(attempt\.link\);\s*if \(!dispatch\.begin\(\)\) return;\s*attempt\.handle = nativeBeginPairing/)
  expect(backend).toMatch(/if \(!recovery\.promote\(attempt\.link, desktop, store\)\)[\s\S]*paired\.put\(attempt\.id,[\s\S]*attempt\.callback\.approved\(desktop\)/)
  expect(journal).toMatch(/store\.addApproved\(approved\);\s*remove\(link\.id\);/)
  expect(journal).not.toContain('copyCode')
  expect(activity).not.toContain('store.addApproved')
})

it('AndroidPairing_InterruptedIndexRestoresOnlyUnderOriginalVerifiedReceipt_002', () => {
  const restore = backend.slice(backend.indexOf('    private void restoreInterrupted'), backend.indexOf('    boolean verified'))
  expect(restore.match(/keys\.open\(link\.id/g)).toHaveLength(3)
  expect(restore).toMatch(/nativeReadPairedHostId[\s\S]*!link\.accepts\(verified\)[\s\S]*recovery\.promote\(link, desktop, store\)/)
  expect(restore).not.toContain('nativeBeginPairing')
  expect(restore).not.toContain('loadShares')

  expect(journal).toMatch(/if \(!file\(link\.id\)\.getBaseFile\(\)\.exists\(\)\) return false;/)
})

it('AndroidPairing_CancelWaitsForTheWorkerAndPreservesAnAlreadyCommittedResult_003', () => {
  const cancelUi = activity.slice(activity.indexOf('private void cancelEnrollment('), activity.indexOf('private void finishEnrollment('))
  expect(cancelUi).toContain('cancellingEnrollment = true')
  expect(cancelUi).not.toMatch(/enrollmentEpoch\+\+|pairingPending = false/)
  expect(cancelUi).toMatch(/backend\.cancelEnrollment\(removed -> runOnUiThread\(\(\) ->[\s\S]*finishEnrollment\(epoch,/)
  expect(activity).toMatch(/finishEnrollment\(epoch, PairingNotice\.SAVED\)/)
  const cancelWorker = backend.slice(backend.indexOf('void cancelEnrollment('), backend.indexOf('@Override public void close()'))
  expect(cancelWorker).toMatch(/dispatch\.cancelBeforeSend\(\);\s*executor\.execute\(\(\) -> \{[\s\S]*Attempt attempt = pending;\s*if \(attempt == null \|\| attempt\.dispatch != dispatch\) return;[\s\S]*recovery\.remove\(attempt\.id\);[\s\S]*cancelPending\(\);[\s\S]*completion\.accept\(removed\)/)
  expect(journal).toMatch(/target\.delete\(\);[\s\S]*!base\.exists\(\)[\s\S]*"\.new"[\s\S]*"\.bak"/)
})

it('rechecks only the selected saved device after initial local verification failed', () => {
  const cards = activity.slice(activity.indexOf('private void renderDevices'), activity.indexOf('private void showDeviceSettings'))
  expect(cards).toContain('retrySavedDesktop(row)')
  const retry = activity.slice(activity.indexOf('private void retrySavedDesktop'), activity.indexOf('private void showDeviceSettings'))
  expect(retry).toMatch(/restoringDevices[\s\S]*canUseDesktop\(desktop\)/)
  expect(retry).toMatch(/backend\.recheckSavedDesktop\(desktop, identities,/)
  const worker = backend.slice(backend.indexOf('    void recheckSavedDesktop'), backend.indexOf('    private void restoreInterrupted'))
  expect(worker).toContain('verifySavedDesktop(desktop, keys)')
  expect(worker).toMatch(/keys\.open\(desktop\.localId,[\s\S]*nativeReadPairedHostId[\s\S]*desktop\.hostId\.equals\(verified\)[\s\S]*paired\.putIfAbsent/)
  expect(worker).not.toMatch(/restoreInterrupted|recovery\.promote|nativeBeginPairing|loadShares|keys\.create/)
})

it('restores locally verified membership for the previously selected device first', () => {
  const create = activity.slice(activity.indexOf('public void onCreate('), activity.indexOf('public void onConfigurationChanged('))
  expect(create).toMatch(/selected = UUID\.fromString\(last\);[\s\S]*restoreInitialDevices\(\);/)
  expect(create).toMatch(/rows = ordinaryReadOrder\(\);[\s\S]*backend\.restore\(rows, identities,/)
  const restore = backend.slice(backend.indexOf('    void restore('), backend.indexOf('    void recheckSavedDesktop('))
  expect(restore).toContain('restoreNextSavedDesktop(candidates.iterator(), keys, completed);')
  expect(restore).toMatch(/if \(closed\.get\(\)\) return;\s*if \(candidates\.hasNext\(\)\) \{\s*verifySavedDesktop\(candidates\.next\(\), keys\);[\s\S]*?activity\.runOnUiThread\(\(\) -> \{\s*if \(!activity\.isDestroyed\(\)\) restoreNextSavedDesktop\(candidates, keys, completed\);/)
  expect(restore).toMatch(/return;\s*\}\s*restoreInterrupted\(keys\);[\s\S]*?if \(!closed\.get\(\) && !activity\.isDestroyed\(\)\) completed\.run\(\);/)
})

it('reports an unsuccessful manual recheck only while the device screen is visible', () => {
  const retry = activity.slice(activity.indexOf('private void retrySavedDesktop'), activity.indexOf('private void showDeviceSettings'))
  expect(retry).toMatch(/recheckingSavedDesktop = null;\s*if \(active && !showingSessions && !showingProjects && !showingSettings\) \{\s*render\(\);\s*if \(projectionForeground && !canUseDesktop\(desktop\)\)\s*android\.widget\.Toast\.makeText/)
})

it('retries skipped cold-start pairing verification from the unreadable device index card', () => {
  const retry = activity.slice(activity.indexOf('private void restoreInitialDevices('), activity.indexOf('public void onConfigurationChanged('))
  expect(retry).toMatch(/if \(!initialRestorePending \|\| backend == null\) return;[\s\S]*?rows = ordinaryReadOrder\(\);[\s\S]*?catch \(IOException ignored\) \{\s*return;\s*\}\s*initialRestorePending = false;[\s\S]*?backend\.restore\(rows, identities,/)
  expect(activity).toMatch(/super\.onStart\(\);\s*restoreInitialDevices\(\);/)
  expect(activity).toMatch(/home\.action\(card, "重试", true, \(\) -> \{\s*restoreInitialDevices\(\);\s*render\(\);\s*\}\)/)
})

it('resumes pending local verification on the existing foreground maintenance tick', () => {
  const tick = activity.slice(activity.indexOf('private void retryOrdinarySessionsWhileForeground()'), activity.indexOf('private void schedulePreparingCatalogueRetry('))
  expect(tick).toMatch(/if \(!active \|\| !projectionForeground\) return;\s*restoreInitialDevices\(\);/)
  expect(tick).toContain('postDelayed(retryOrdinarySessions, ORDINARY_RETRY_MS)')
})

it('routes a saved but unverified session device to its existing credentials recheck', () => {
  const start = activity.indexOf('private boolean renderDesktop(')
  const unverified = activity.slice(start, activity.indexOf('DesktopBackend.State state =', start))
  expect(unverified).toMatch(/if \(!canUseDesktop\(desktop\)\)[\s\S]*if \(backend != null && !checking\)[\s\S]*home\.action\(card, "前往设备验证配对", false, \(\) -> navigateHome\(false\)\);/)
  expect(unverified).not.toMatch(/loadShares|showPairingOptions|recheckSavedDesktop\(/)
})
