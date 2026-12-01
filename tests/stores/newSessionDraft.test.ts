import { beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { useNewSessionDraftStore, argvFromLines } from '@/stores/newSessionDraft'
import { useCliProfilesStore } from '@/stores/cliProfiles'
import { useProjectsStateStore } from '@/stores/projectsState'
import type { ProjectsState } from '@/types/app'
import { useNativeTabsStore } from '@/stores/nativeTabs'
import type { CliProfile } from '@/types/profile'
const io = vi.hoisted(() => ({ patch: vi.fn(), list: vi.fn(), availability: vi.fn(), getState: vi.fn(), setPreference: vi.fn() }))
vi.mock('@/api/tauri', () => ({ getProjectsState: io.getState, setProjectLaunchPreference: io.setPreference }))
vi.mock('@/api/cliAvailability', () => ({ cliGetAvailability: io.availability }))
vi.mock('@/api/cli', () => ({ cliPatchProfile: io.patch, cliListProfiles: io.list }))
const project = { projectKey: '/repo', projectPath: '/repo' }
function config(id: string, cli: 'claude' | 'codex' = 'codex'): CliProfile {
  return { id, cli, revision: '1', name: id, launcher: { kind: 'native' }, programPath: { mode: 'set', value: `/tools/${cli}` }, defaultArgs: { mode: 'inherit' }, skipPermissions: { mode: 'inherit' }, observer: { mode: 'inherit' }, env: {} }
}
let persisted: ProjectsState
beforeEach(() => {
  localStorage.clear(); setActivePinia(createPinia()); vi.clearAllMocks()
  persisted = { pinnedProjects: [], archivedSessions: {}, launchPreferences: {} }
  io.list.mockResolvedValue({ revision: '0', profiles: [] })
  io.availability.mockImplementation(async (profileId, profileRevision) => ({ profileId, profileRevision, cli: useCliProfilesStore().profile(profileId)?.cli, state: 'available-unverified', hostStatus: 'available', certified: false }))
  io.getState.mockImplementation(async () => structuredClone(persisted))
  io.setPreference.mockImplementation(async (path, preference) => {
    persisted.launchPreferences![path] = structuredClone(preference)
    return structuredClone(persisted)
  })
})
describe('New session draft', () => {
  // 已有配置同样需要本次精确修订的预检；读取失败或宿主不可用都不能进入 Native admission。
  it.each(['configuration-required', 'unavailable'])('Draft_ExistingConfigurationPreflight_014: %s', async state => {
    const profiles = useCliProfilesStore(); profiles.profiles = [config('cx')]; profiles.status = 'loaded'
    io.availability.mockResolvedValue({ profileId: 'cx', profileRevision: '1', cli: 'codex', state, hostStatus: 'available', certified: false, issue: { code: state === 'configuration-required' ? 'PROGRAM_TRUST_REQUIRED' : 'PROGRAM_UNAVAILABLE', retryable: false } })
    await expect(useNewSessionDraftStore().prepareInput({ ...project, cli: 'codex', launchConfigId: 'cx', launchConfigRevision: '1' })).rejects.toThrow('LAUNCH_CONFIGURATION_REQUIRED')
    expect(io.patch).not.toHaveBeenCalled()
    expect(io.availability).toHaveBeenCalledWith('cx', '1')
  })
  it.each(['read-failed', 'host-unavailable', 'profile-changed'])('Draft_UnverifiedPreflightDoesNotAdmit_015: %s', async reason => {
    const profiles = useCliProfilesStore(); profiles.profiles = [config('cx')]; profiles.status = 'loaded'
    io.availability.mockImplementation(async () => {
      if (reason === 'read-failed') throw new Error('/private/SECRET')
      if (reason === 'profile-changed') profiles.profiles[0].revision = '2'
      return { profileId: 'cx', profileRevision: '1', cli: 'codex', state: 'available-unverified', hostStatus: reason === 'host-unavailable' ? 'unavailable' : 'available', certified: false }
    })
    await expect(useNewSessionDraftStore().prepareInput({ ...project, cli: 'codex' })).rejects.toThrow('NEW_SESSION_PREPARATION_FAILED')
    expect(io.patch).not.toHaveBeenCalled()
  })
  it('Draft_ExactArguments_001', () => {
    expect(argvFromLines('two words\r\n\n--literal= x\n"quoted"')).toEqual(['two words', '', '--literal= x', '"quoted"'])
    const draft = useNewSessionDraftStore(); draft.open(project, 'codex'); draft.rawEnabled = true; draft.argvText = 'two words\n';
    expect(draft.toInput().action).toEqual({ kind: 'raw', argv: ['two words', ''] })
    draft.setArgvFormat('json'); expect(draft.argvText).toBe('["two words",""]')
    draft.argvText = '["a\\nb", "", "two words"]'; expect(draft.toInput().action).toEqual({ kind: 'raw', argv: ['a\nb', '', 'two words'] })
    expect(() => draft.setArgvFormat('lines')).toThrow('ARGV_REQUIRES_JSON')
    expect(draft.argvFormat).toBe('json')
    draft.argvText = 'echo hi'; expect(() => draft.toInput()).toThrow('INVALID_RAW_ARGV_JSON')
  })
  it('Draft_PreferencePriority_002', async () => {
    const profiles = useCliProfilesStore(); profiles.profiles = [config('default'), config('recent'), config('other')]; profiles.status = 'loaded'
    const draft = useNewSessionDraftStore(); draft.setDefault('codex', 'default')
    await draft.recordSuccess(project.projectPath, 'codex', 'recent')
    expect(draft.preferred(project, 'codex')?.id).toBe('recent')
    expect(draft.preferred({ projectPath: '/different' }, 'codex')?.id).toBe('default')
    profiles.profiles = profiles.profiles.filter(p => p.id !== 'recent')
    expect(draft.preferred(project, 'codex')?.id).toBe('default')
    draft.open(project, 'codex'); draft.launchConfigId = 'other'
    expect(draft.toInput()).toMatchObject({ launchConfigId: 'other', launchConfigRevision: '1' })
    expect(draft.preferred(project, 'codex')?.id).toBe('default')
  })
  it.each(['claude', 'codex', 'antigravity'] as const)('Draft_SafeDefaultOnlyExplicit_003: %s', async cli => {
    const profiles = useCliProfilesStore(); profiles.status = 'loaded'
    const draft = useNewSessionDraftStore(); draft.open(project, cli)
    expect(draft.cliAvailability[cli]).toBe('unknown'); expect(io.patch).not.toHaveBeenCalled()
    io.patch.mockImplementation(async (_rev, patch) => ({ revision: '1', profiles: [{ ...patch.profile, revision: '1' }] }))
    io.availability.mockResolvedValue({ profileId: `desk-safe-${cli}`, profileRevision: '1', cli, state: 'configuration-required', hostStatus: 'available', certified: false, issue: { code: 'PROGRAM_TRUST_REQUIRED', retryable: false } })
    await expect(draft.prepareInput({ ...project, cli })).rejects.toThrow('LAUNCH_CONFIGURATION_REQUIRED')
    expect(profiles.profile(`desk-safe-${cli}`)?.skipPermissions).toEqual(cli === 'claude' ? { mode: 'set', value: false } : { mode: 'inherit' })
    expect(io.patch).toHaveBeenCalledTimes(1)
    const patch = io.patch.mock.calls[0][1]; expect(patch.profile.observer).toEqual({ mode: 'set', value: cli !== 'antigravity' }); expect(patch.profile.env).toEqual({}); expect(patch.profile.defaultArgs).toEqual({ mode: 'set', value: [] })
  })
  it.each(['REVISION_CONFLICT', 'COMMIT_STATE_UNKNOWN'])('Draft_ConflictDoesNotReplay_004: %s', async code => {
    useCliProfilesStore().status = 'loaded'; io.patch.mockRejectedValue({ code }); io.list.mockResolvedValueOnce({ revision: '0', profiles: [] }).mockResolvedValue({ revision: '2', profiles: [config('arrived')] })
    const draft = useNewSessionDraftStore()
    await expect(draft.prepareInput({ ...project, cli: 'codex' })).rejects.toThrow('NEW_SESSION_PREPARATION_FAILED')
    expect(io.patch).toHaveBeenCalledTimes(1); expect(io.list).toHaveBeenCalledTimes(2)
    expect(useCliProfilesStore().profiles[0].id).toBe('arrived')
  })
  // 安全默认配置的最新CAS读取失败时，不得使用缓存版本写入或暴露原始异常。
  it('Draft_DefaultReadFailureNoWrite_013', async () => {
    useCliProfilesStore().status = 'loaded'
    io.list.mockRejectedValue(new Error('/private/TOKEN unavailable'))
    await expect(useNewSessionDraftStore().prepareInput({ ...project, cli: 'codex' })).rejects.toThrow('NEW_SESSION_PREPARATION_FAILED')
    expect(io.patch).not.toHaveBeenCalled()
  })
  it('Draft_OnlyVerifiedExecutableFailureDisables_005', () => {
    const profiles = useCliProfilesStore(); profiles.profiles = [config('cx')]; profiles.status = 'loaded'
    const draft = useNewSessionDraftStore(); expect(draft.cliAvailability.claude).toBe('unknown')
    const tabs = useNativeTabsStore(); const tab = tabs.create({ cli: 'codex', projectId: 'p', projectPath: '/repo', profileId: 'cx', profileRevision: '1', action: { kind: 'new' } })
    tabs.markError(tab.tabId, 'PROGRAM_UNAVAILABLE')
    expect(draft.cliAvailability.codex).toBe('unavailable'); expect(draft.cliAvailability.claude).toBe('unknown')
  })
  it('Draft_AvailabilityUsesTheRequestedProject_006', async () => {
    const profiles = useCliProfilesStore(); profiles.profiles = [config('cx'), config('broken')]; profiles.status = 'loaded'
    const draft = useNewSessionDraftStore(); await draft.recordSuccess('/other', 'codex', 'broken'); draft.open({ projectPath: '/other', projectKey: '/other' }, 'codex')
    const tabs = useNativeTabsStore(); const tab = tabs.create({ cli: 'codex', projectId: 'p', projectPath: '/other', profileId: 'broken', profileRevision: '1', action: { kind: 'new' } }); tabs.markError(tab.tabId, 'PROGRAM_UNAVAILABLE')
    expect(draft.availabilityFor(project).codex).toBe('unknown')
    expect(draft.availabilityFor({ projectPath: '/other' }).codex).toBe('unavailable')
  })

  it('scans tab evidence once and preserves latest matching revision and insertion ties', () => {
    const profiles = useCliProfilesStore()
    profiles.profiles = [config('cx'), config('cc', 'claude')]
    const tabs = useNativeTabsStore()
    const draft = useNewSessionDraftStore()
    let visits = 0
    const add = (index: number, cli: 'codex' | 'claude', profileId: string, revision: string, time: number, failed = false) => {
      const created = tabs.create({ cli, projectId: 'p', projectPath: '/repo', profileId, profileRevision: revision, action: { kind: 'new' } })
      const tab = tabs.tab(created.tabId)!
      tab.status = failed ? 'failed' : 'running'
      tab.errorCode = failed ? 'PROGRAM_UNAVAILABLE' : null
      tab.lastActivityAt = time
      Object.defineProperty(tab, 'cli', { get: () => { visits++; return cli } })
      expect(tabs.tabs.size).toBe(index + 1)
      return tab
    }
    for (let i = 0; i < 1020; i++) add(i, i % 2 ? 'claude' : 'codex', i % 2 ? 'cc' : 'cx', '1', i)
    const failed = add(1020, 'codex', 'cx', '1', 2000, true)
    add(1021, 'codex', 'cx', '2', 3000)
    add(1022, 'codex', 'different', '1', 4000)
    add(1023, 'codex', 'cx', '1', 2000)
    visits = 0
    expect(draft.availabilityFor(project)).toEqual({ claude: 'available', codex: 'available', opencode: 'unknown', antigravity: 'unknown' })
    expect(visits).toBe(1024)
    failed.lastActivityAt = 2001
    expect(draft.availabilityFor(project).codex).toBe('unavailable')
  })

  it('Draft_PreflightUnavailableIsScopedAndNeverLaunchSuccess_007', async () => {
    const profiles = useCliProfilesStore(); profiles.profiles = [config('cx'), config('cc', 'claude')]; profiles.status = 'loaded'
    io.availability.mockImplementation(async (id, revision) => ({ profileId: id, profileRevision: revision, cli: id === 'cx' ? 'codex' : 'claude', state: id === 'cx' ? 'unavailable' : 'available-unverified', hostStatus: 'available', certified: false, ...(id === 'cx' ? { issue: { code: 'PROGRAM_UNAVAILABLE', retryable: false } } : {}) }))
    const draft = useNewSessionDraftStore(); await draft.refreshAvailability()
    expect(draft.cliAvailability).toEqual({ claude: 'unknown', codex: 'unavailable', opencode: 'unknown', antigravity: 'unknown' })
    expect(localStorage.getItem('cc-desk-launch-preferences-v1')).toBeNull()
    profiles.profiles[0].revision = '2'
    expect(draft.cliAvailability.codex).toBe('unknown')
  })

  it('Draft_ExplicitRefreshCanClearOldUnavailableEvidence_008', async () => {
    const now = vi.spyOn(Date, 'now').mockReturnValue(100)
    const profiles = useCliProfilesStore(); profiles.profiles = [config('cx')]; profiles.status = 'loaded'
    const draft = useNewSessionDraftStore(); const tabs = useNativeTabsStore()
    const tab = tabs.create({ cli: 'codex', projectId: 'p', projectPath: '/repo', profileId: 'cx', profileRevision: '1', action: { kind: 'new' } }); tabs.markError(tab.tabId, 'PROGRAM_UNAVAILABLE')
    expect(draft.cliAvailability.codex).toBe('unavailable')
    now.mockReturnValue(200); io.availability.mockResolvedValue({ profileId: 'cx', profileRevision: '1', cli: 'codex', state: 'available-unverified', hostStatus: 'available', certified: false })
    await draft.refreshAvailability(); expect(draft.cliAvailability.codex).toBe('unknown')
    now.mockRestore()
  })

  it('Draft_CanonicalPreloadedPreferenceWins_009', async () => {
    const profiles = useCliProfilesStore(); profiles.profiles = [config('default'), config('canonical'), config('stale-local')]; profiles.status = 'loaded'
    localStorage.setItem('cc-desk-launch-preferences-v1', JSON.stringify({ recent: { '["/repo","codex"]': 'stale-local' }, defaults: { codex: 'default' } }))
    persisted.launchPreferences = { '/repo': { lastCli: 'codex', codexLaunchConfigId: 'canonical', claudeLaunchConfigId: 'untouched-claude' } }
    const draft = useNewSessionDraftStore()
    draft.open(project, 'codex')
    const pendingInput = draft.toInput()
    expect(pendingInput.launchConfigId).toBeUndefined()
    const input = await draft.prepareInput(pendingInput)
    expect(input.launchConfigId).toBe('canonical')
    expect(draft.preferred(project, 'codex')?.id).toBe('canonical')
    expect(io.setPreference).not.toHaveBeenCalled()
  })
  it('Draft_ConfirmedSuccessUsesCanonicalSingleWriter_010', async () => {
    const profiles = useCliProfilesStore(); profiles.profiles = [config('default'), config('success')]
    persisted.launchPreferences = { '/repo': { lastCli: 'claude', claudeLaunchConfigId: 'existing-claude', codexLaunchConfigId: 'default' } }
    await useProjectsStateStore().load()
    const draft = useNewSessionDraftStore(); await draft.recordSuccess('/repo', 'codex', 'success')
    expect(io.setPreference).toHaveBeenCalledOnce()
    expect(persisted.launchPreferences?.['/repo']).toEqual({ lastCli: 'codex', claudeLaunchConfigId: 'existing-claude', codexLaunchConfigId: 'success', opencodeLaunchConfigId: null, antigravityLaunchConfigId: null })
    expect(useProjectsStateStore().launchPreferences.get('/repo')?.codexLaunchConfigId).toBe('success')
    expect(localStorage.getItem('cc-desk-launch-preferences-v1')).toBeNull()
  })

  it('Draft_UnknownCommitReconcilesBeforeNextCliWrite_011', async () => {
    const profiles = useCliProfilesStore(); profiles.profiles = [config('cc', 'claude'), config('cx')]
    useProjectsStateStore().loaded = true
    let releaseRecovery!: (value: ProjectsState) => void
    io.getState.mockReturnValue(new Promise<ProjectsState>(resolve => { releaseRecovery = resolve }))
    io.setPreference.mockImplementation(async (path, preference) => {
      persisted.launchPreferences![path] = structuredClone(preference)
      if (preference.lastCli === 'claude') throw new Error('lost acknowledgement after commit')
      return structuredClone(persisted)
    })
    const draft = useNewSessionDraftStore()
    const results = Promise.allSettled([draft.recordSuccess('/repo', 'claude', 'cc'), draft.recordSuccess('/repo', 'codex', 'cx')])
    await flushPromises(); const writesBeforeRecovery = io.setPreference.mock.calls.length
    releaseRecovery(structuredClone(persisted)); const settled = await results
    expect(writesBeforeRecovery).toBe(1)
    expect(settled.map(result => result.status)).toEqual(['rejected', 'fulfilled'])
    expect(persisted.launchPreferences?.['/repo']).toEqual({ lastCli: 'codex', claudeLaunchConfigId: 'cc', codexLaunchConfigId: 'cx', opencodeLaunchConfigId: null, antigravityLaunchConfigId: null })
    expect(io.setPreference).toHaveBeenCalledTimes(2)
  })
  it('Draft_UnverifiedRecoveryBlocksQueuedPreferenceWrite_012', async () => {
    const profiles = useCliProfilesStore(); profiles.profiles = [config('cc', 'claude'), config('cx')]
    const projects = useProjectsStateStore(); projects.loaded = true
    io.getState.mockRejectedValue(new Error('read unavailable'))
    io.setPreference.mockImplementation(async (path, preference) => {
      persisted.launchPreferences![path] = structuredClone(preference)
      if (preference.lastCli === 'claude') throw new Error('lost acknowledgement after commit')
      return structuredClone(persisted)
    })
    const draft = useNewSessionDraftStore()
    const settled = await Promise.allSettled([draft.recordSuccess('/repo', 'claude', 'cc'), draft.recordSuccess('/repo', 'codex', 'cx')])
    expect(settled.map(result => result.status)).toEqual(['rejected', 'rejected'])
    expect(io.setPreference).toHaveBeenCalledOnce()
    expect(persisted.launchPreferences?.['/repo']?.claudeLaunchConfigId).toBe('cc')
    expect(projects.loaded).toBe(false)
  })

})
