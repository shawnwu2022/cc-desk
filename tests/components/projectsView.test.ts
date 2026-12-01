import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { mount, flushPromises, type VueWrapper } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { createI18n } from 'vue-i18n'
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import App from '@/App.vue'
import { useShellStore } from '@/stores/shell'
import { useAppStore } from '@/stores/app'
import { useCliSupportStore } from '@/stores/cliSupport'
import { useUnifiedSessionsStore } from '@/stores/unifiedSessions'
import { useNativeTabsStore } from '@/stores/nativeTabs'
import { useSessionStore } from '@/stores/session'
import { useWorkspaceStore } from '@/stores/workspace'
import { useProjectManagementStore } from '@/stores/projectManagement'
import * as projectPaths from '@/utils/path'
import * as projectNames from '@/utils/displayName'
import { useProjectsStateStore } from '@/stores/projectsState'
import en from '@/i18n/locales/en'
import zh from '@/i18n/locales/zh'
import type { SessionAdapter, UnifiedSession } from '@/types/unifiedSession'
vi.mock('@/utils/platform', () => ({ isMac: false, isWindows: true, ctrl: 'Ctrl' }))
vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: () => ({ isMaximized: async () => false, onResized: async () => () => {} }) }))
vi.mock('@xterm/xterm', () => ({ Terminal: class {} }))
vi.mock('@/composables/useUnifiedWorkspaceRuntime', async () => { const { ref } = await import('vue'); return { useUnifiedWorkspaceRuntime: () => ({ openSessions: ref([]), cliAvailability: ref({}), error: ref(null) }) } })
const mounted: VueWrapper[] = []
beforeEach(() => {
  clearMocks(); setActivePinia(createPinia()); useProjectsStateStore().loaded = true
  useAppStore().loadStatus = 'loaded'
  mockIPC(command => {
    if (command === 'get_app_config') return { language: 'en', terminalTheme: 'cc-box-light', claudeEnvVars: { TEST: 'x' } }
    if (command === 'update_app_config') return undefined
    if (command === 'cli_list_projects') return { revision: '0', projects: [] }
    if (command === 'get_projects') return []
    return undefined
  })
})
afterEach(() => { mounted.splice(0).forEach(w => w.unmount()); document.body.innerHTML = ''; clearMocks(); vi.restoreAllMocks() })
function render(locale = 'en') {
  useShellStore().navigate('projects')
  const wrapper = mount(App, { attachTo: document.body, global: { plugins: [createI18n({ legacy: false, locale, messages: { en, zh } })], stubs: { UnifiedTerminalHost: true, SettingsView: true } } })
  mounted.push(wrapper); return wrapper
}
describe('Unified project management page', () => {
  it('explains in Chinese that other project sources remain usable after a partial read', async () => {
    const wrapper = render('zh')
    await flushPromises()
    useProjectManagementStore().error = 'projectsPartialAvailability'
    await flushPromises()
    expect(wrapper.text()).toContain('部分项目来源未能加载。已加载的项目和其他工具仍可正常使用。')
    expect(wrapper.findAll('button').some(button => button.text() === zh.retry)).toBe(true)
  })

  it('normalizes each session path once per project projection', () => {
    const path = 'C:/Work/Desk'
    const variant = 'c:\\WORK\\Desk\\'
    const count = 2_048
    useAppStore().cachedProjects = [{ path, name: 'Desk' }]
    const catalog = useUnifiedSessionsStore()
    catalog.sessions = Array.from({ length: count }, (_, index): UnifiedSession => ({
      id: `history:${index}`, adapterSessionId: `history:${index}`, projectKey: 'c:/work/desk', projectPath: variant,
      cli: 'codex', runtime: 'native-cli', title: 'History', processState: 'stopped', attentionState: 'none',
      lastActivityAt: index, archived: index === 7, opened: false, resumable: true,
    }))
    const normalize = vi.spyOn(projectPaths, 'normalizePath')
    const management = useProjectManagementStore()
    const [group] = management.groups
    expect(group).toMatchObject({ projectPath: path, projectKey: 'c:/work/desk', name: 'Desk', lastActivityAt: count - 1 })
    expect(group.sessions).toHaveLength(count - 1)
    expect(group.sessions.some(row => row.archived)).toBe(false)
    expect(normalize.mock.calls.filter(([value]) => value === variant)).toHaveLength(count)
    normalize.mockClear()
    catalog.sessions = [...catalog.sessions]
    expect(management.groups[0]).toBe(group)
    expect(normalize.mock.calls.filter(([value]) => value === variant)).toHaveLength(count)
  })

  it('reuses the ownership index and updates it when tabs and preparations change', async () => {
    const path = 'C:/work/desk', variant = 'c:\\WORK\\desk\\', other = 'C:/work/other'
    const management = useProjectManagementStore(), catalog = useUnifiedSessionsStore()
    const legacy = useSessionStore(), native = useNativeTabsStore()
    catalog.sessions = [false, true].map(archived => ({
      id: `history:${archived}`, adapterSessionId: `history:${archived}`, projectKey: path.toLowerCase(), projectPath: path,
      cli: 'codex', runtime: 'native-cli', title: 'History', processState: 'stopped', attentionState: 'none',
      lastActivityAt: 1, archived, opened: false, resumable: true,
    }))
    const preparing = vi.spyOn(catalog, 'isPreparingSession')
    expect(management.openCount(path)).toBe(0)
    expect(management.openCount(variant)).toBe(0)
    expect(management.openCount(other)).toBe(0)
    expect(preparing).toHaveBeenCalledTimes(2)

    const legacyId = 'legacy-owner'
    legacy.tabs.set(legacyId, { tabId: legacyId, projectPath: variant, ptyId: null, sessionId: null,
      name: 'Legacy', status: 'stopped', createdAt: 1, lastActiveAt: 1, working: false, pending: false, isResume: false })
    const nativeTab = native.create({ cli: 'codex', projectId: 'other', projectPath: other, profileId: 'p', profileRevision: '1', action: { kind: 'new' } })
    expect(management.openCount(path)).toBe(1)
    expect(management.openCount(other)).toBe(1)
    native.close(nativeTab.tabId)
    await legacy.closeTab(legacyId)
    expect(management.openCount(variant)).toBe(0)
    expect(management.openCount(other)).toBe(0)

    useCliSupportStore().setCliEnabled('codex', true)
    let finish!: () => void
    catalog.configureCreationPreparer(async input => {
      await new Promise<void>(resolve => { finish = resolve })
      return input
    })
    const pending = catalog.createSession({ cli: 'codex', projectKey: path.toLowerCase(), projectPath: variant })
    void pending.catch(() => undefined)
    const pendingId = catalog.sessions.find(row => row.preparationState === 'pending')!.id
    expect(management.openCount(path)).toBe(1)
    await catalog.closeSession(pendingId)
    expect(management.openCount(path)).toBe(0)
    finish()
    await expect(pending).rejects.toThrow('NEW_SESSION_CANCELLED')
  })

  it('Projects_CloseBatchCannotDisappearWhileBusy_012', async () => {
    const tabs = useNativeTabsStore(), catalog = useUnifiedSessionsStore()
    const owned = ['a', 'b'].map(title => tabs.create({ cli: 'codex', projectId: 'one', projectPath: 'C:/work/one', profileId: 'p', profileRevision: '1', action: { kind: 'new' }, title }))
    let rows: UnifiedSession[] = owned.map(tab => ({ id: `native-tab:${tab.tabId}`, adapterSessionId: tab.tabId,
      projectKey: 'c:/work/one', projectPath: tab.projectPath, cli: 'codex', runtime: 'native-cli', title: tab.title,
      processState: 'running', attentionState: 'none', lastActivityAt: 1, archived: false, opened: true, resumable: true }))
    let release!: () => void
    const waiting = new Promise<void>(resolve => { release = resolve })
    catalog.configureAdapters([{ runtime: 'native-cli', listSessions: async () => rows, captureOwnership: (id: string) => {
      const row = rows.find(row => row.id === id)!, owner = tabs.tab(row.adapterSessionId)
      return () => tabs.tab(row.adapterSessionId) === owner
    }, closeSession: async (id: string) => {
      if (id === `native-tab:${owned[0].tabId}`) { await waiting; throw new Error('SOURCE_BUSY') }
      const row = rows.find(row => row.id === id)!
      tabs.close(row.adapterSessionId); rows = rows.filter(row => row.id !== id)
    } } as unknown as SessionAdapter])
    await catalog.refresh()
    render(); await flushPromises()
    const management = useProjectManagementStore()
    management.beginCloseSessions({ projectKey: 'c:/work/one', projectPath: 'C:/work/one' }); await flushPromises()
    document.querySelector<HTMLElement>('[data-confirm-project-close]')!.click(); await flushPromises()
    const cancel = document.querySelector<HTMLButtonElement>('[data-cancel-project-action]')!
    const disabled = cancel.disabled
    cancel.click(); await flushPromises()
    document.querySelector('[role="dialog"]')?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    await flushPromises()
    document.querySelector<HTMLElement>('.ui-dialog-header .ui-icon-button')?.click(); await flushPromises()
    const retainedWhileBusy = management.dialog?.kind === 'close-sessions'
    release(); await flushPromises()
    expect(disabled).toBe(true)
    expect(retainedWhileBusy).toBe(true)
    expect(management.dialog?.kind).toBe('close-sessions')
    expect(management.error).toBe('projectCloseSessionsPartial')
    expect(tabs.tab(owned[0].tabId)).toBeDefined()
    expect(tabs.tab(owned[1].tabId)).toBeUndefined()
    document.querySelector<HTMLElement>('[data-cancel-project-action]')!.click(); await flushPromises()
    expect(management.dialog).toBeNull()
  })
  it('Projects_CloseProjectConfirmationUsesFrozenSessionSet_011', async () => {
    const tabs = useNativeTabsStore(), catalog = useUnifiedSessionsStore()
    const first = tabs.create({ cli: 'codex', projectId: 'one', projectPath: 'C:/work/one', profileId: 'p', profileRevision: '1', action: { kind: 'new' } })
    const other = tabs.create({ cli: 'codex', projectId: 'two', projectPath: 'C:/work/two', profileId: 'p', profileRevision: '1', action: { kind: 'new' } })
    let rows: UnifiedSession[] = [first, other].map(tab => ({ id: `native-tab:${tab.tabId}`, adapterSessionId: tab.tabId,
      projectKey: tab.projectPath.toLowerCase(), projectPath: tab.projectPath, cli: 'codex', runtime: 'native-cli', title: 'Open',
      processState: 'running', attentionState: 'none', lastActivityAt: 1, archived: false, opened: true, resumable: true }))
    const close = vi.fn(async (id: string) => { const row = rows.find(row => row.id === id)!; tabs.close(row.adapterSessionId); rows = rows.filter(row => row.id !== id) })
    const archive = vi.fn()
    catalog.configureAdapters([{ runtime: 'native-cli', listSessions: async () => rows, captureOwnership: (id: string) => {
      const row = rows.find(row => row.id === id)!; const tab = tabs.tab(row.adapterSessionId); return () => tabs.tab(row.adapterSessionId) === tab
    }, closeSession: close, archiveSession: archive } as unknown as SessionAdapter])
    await catalog.refresh()
    const wrapper = render(); await flushPromises()
    await wrapper.get('[data-project-path="C:/work/one"] [data-project-overflow]').trigger('click'); await flushPromises()
    document.querySelector<HTMLElement>('[data-item-id="close-project-sessions"]')!.click(); await flushPromises()
    expect(close).not.toHaveBeenCalled()
    expect(document.querySelector('[role="dialog"]')?.textContent).toContain('History stays available')
    document.querySelector<HTMLElement>('[data-cancel-project-action]')!.click(); await flushPromises()
    expect(close).not.toHaveBeenCalled()
    const management = useProjectManagementStore()
    await management.action({ action: 'close-project-sessions', projectKey: 'c:/work/one', projectPath: 'C:/work/one' }); await flushPromises()
    useWorkspaceStore().projects = [{ projectId: 'replacement', hostId: 'host', sourcePathKey: 'new', selectedPath: 'C:/work/one', canonicalPath: null,
      alias: { mode: 'inherit' }, pinned: { mode: 'inherit' }, hidden: { mode: 'inherit' } }]
    document.querySelector<HTMLElement>('[data-confirm-project-close]')!.click(); await flushPromises()
    expect(close).not.toHaveBeenCalled(); expect(management.error).toBe('projectCloseSessionsPartial')
    management.closeDialog(); await flushPromises()
    await useProjectManagementStore().action({ action: 'close-project-sessions', projectKey: 'c:/work/one', projectPath: 'C:/work/one' }); await flushPromises()
    document.querySelector<HTMLElement>('[data-confirm-project-close]')!.click(); await flushPromises()
    expect(close.mock.calls).toEqual([[`native-tab:${first.tabId}`, expect.any(Function)]])
    expect(tabs.tab(other.tabId)).toBeDefined(); expect(archive).not.toHaveBeenCalled()
    expect(document.querySelector('[role="dialog"]')).toBeNull()
  })
  // 页面采用真实项目列表，50个项目支持名称/路径搜索和固定优先排序。
  it('Projects_SearchSortFifty_001', async () => {
    const app = useAppStore()
    app.cachedProjects = Array.from({ length: 50 }, (_, i) => ({ path: `C:/work/project-${i.toString().padStart(2, '0')}`, name: `Project ${i.toString().padStart(2, '0')}`, lastDuration: i }))
    useProjectsStateStore().pinnedProjects = [app.cachedProjects[17].path]
    const catalog = useUnifiedSessionsStore()
    catalog.sessions = [3, 8].map(i => ({ id: `activity-${i}`, projectKey: `c:/work/project-${i.toString().padStart(2, '0')}`, projectPath: `C:/work/project-${i.toString().padStart(2, '0')}`, cli: 'codex', runtime: 'native-cli', title: 'History', processState: 'stopped', attentionState: 'none', lastActivityAt: i, archived: false, resumable: true, adapterSessionId: `activity-${i}` }))
    const wrapper = render(); await flushPromises()
    expect(wrapper.findAll('[data-project-row]')).toHaveLength(50)
    expect(wrapper.findAll('[data-project-row]')[0].attributes('data-project-path')).toBe(app.cachedProjects[17].path)
    expect(wrapper.findAll('[data-project-row]')[1].attributes('data-project-path')).toBe('C:/work/project-08')
    await wrapper.get('[data-project-sort]').setValue('name')
    expect(wrapper.findAll('[data-project-row]')[1].attributes('data-project-path')).toBe('C:/work/project-00')
    await wrapper.get('[data-project-search]').setValue('project-49')
    expect(wrapper.findAll('[data-project-row]')).toHaveLength(1)
    expect(wrapper.get('[data-project-row]').text()).toContain('Project 49')
    const basename = vi.spyOn(projectNames, 'projectBasename')
    await wrapper.get('[data-project-search]').setValue('   ')
    expect(wrapper.findAll('[data-project-row]')).toHaveLength(50)
    expect(basename).not.toHaveBeenCalled()
    await wrapper.get('[data-project-search]').setValue('  PROJECT 49  ')
    expect(wrapper.findAll('[data-project-row]')).toHaveLength(1)
    expect(wrapper.get('[data-project-row]').text()).toContain('Project 49')
  })
  // 超长路径保留首尾可辨识内容，完整路径通过title提供。
  it('Projects_LongPathMiddle_002', async () => {
    const path = `C:/work/${'nested-folder/'.repeat(15)}final-project`
    useAppStore().cachedProjects = [{ path, name: 'Final project' }]
    const wrapper = render(); await flushPromises()
    const element = wrapper.get('[data-project-path-display]')
    expect(element.attributes('title')).toBe(path)
    expect(element.text()).toContain('…'); expect(element.text().endsWith('final-project')).toBe(true)
  })
  // 点击移除只打开清晰确认，不把移除等同删除文件或停止会话。
  it('Projects_RemoveRequiresConfirmation_003', async () => {
    useAppStore().cachedProjects = [{ path: 'C:/work/desk', name: 'Desk' }]
    const wrapper = render(); await flushPromises()
    await wrapper.get('[data-project-overflow]').trigger('click'); await flushPromises()
    document.querySelector<HTMLElement>('[data-item-id="remove-project"]')!.click(); await flushPromises()
    expect(document.querySelector('[role="dialog"]')?.textContent).toContain('Local files and CLI history will stay')
    expect(document.querySelector('[data-confirm-project-remove]')).not.toBeNull()
    document.querySelector<HTMLElement>('[data-cancel-project-action]')!.click(); await flushPromises()
    expect(document.querySelector('[role="dialog"]')).toBeNull()
  })
  // 打开另一项目改变上下文，但不会停止或关闭先前项目的终端。
  it('Projects_OpenChangesContext_004', async () => {
    const catalog = useUnifiedSessionsStore()
    catalog.sessions = [{ id: 'old', projectKey: 'c:/work/old', projectPath: 'C:/work/old', cli: 'codex', runtime: 'native-cli', title: 'Old session', processState: 'running', attentionState: 'none', lastActivityAt: 1, archived: false, resumable: false, adapterSessionId: 'old' }]
    catalog.activeSessionId = 'old'
    useAppStore().cachedProjects = [{ path: 'C:/work/new', name: 'New project' }]
    const wrapper = render(); await flushPromises()
    await wrapper.get('[data-project-path="C:/work/new"] .project-name').trigger('click'); await flushPromises()
    expect(useShellStore().section).toBe('workspace')
    expect(wrapper.get('[data-project-title]').text()).toBe('New project')
    expect(catalog.activeSessionId).toBeNull()
    expect(catalog.sessions.find(row => row.id === 'old')?.processState).toBe('running')
  })
  // 即使目录快照仍显示已结束，真实打开终端也阻止项目移除且不触发停止。
  it('Projects_RemoveBlocksOwnedTabs_005', async () => {
    const tab = useNativeTabsStore().create({ cli: 'codex', projectId: 'p', projectPath: 'C:/work/desk', profileId: 'cx', profileRevision: '1', action: { kind: 'new' } })
    useAppStore().cachedProjects = [{ path: 'C:/work/desk', name: 'Desk' }]
    const management = useProjectManagementStore()
    management.beginRemove({ projectKey: 'c:/work/desk', projectPath: 'C:/work/desk' })
    expect(management.dialog).toBeNull(); expect(management.error).toBe('projectRemoveOpenSessions')
    expect(useNativeTabsStore().tab(tab.tabId)).toBeDefined()
    expect(management.visibleGroups.find(row => row.projectPath === 'C:/work/desk')).toBeDefined()
  })
  // 隐藏目录默认不出现，但明确打开隐藏项目筛选后仍能找回。
  it('Projects_HiddenFilterPreservesAccess_006', async () => {
    mockIPC(command => {
      if (command === 'get_app_config') return { language: 'en', terminalTheme: 'cc-box-light', hiddenProjects: ['C:/work/desk'], claudeEnvVars: { TEST: 'x' } }
      if (command === 'get_projects') return [{ path: 'C:/work/desk', name: 'Desk' }]
      if (command === 'cli_list_projects') return { revision: '0', projects: [] }
      return undefined
    })
    const wrapper = render(); await flushPromises()
    expect(wrapper.findAll('[data-project-row]')).toHaveLength(0)
    const projects = wrapper.get('.projects-view')
    const empty = projects.get('.ui-empty-state')
    expect(empty.get('h3').text()).toBe('All projects are hidden')
    expect(empty.get('button').text()).toBe(en.projectShowHidden)
    await empty.get('button').trigger('click')
    const filter = wrapper.get<HTMLInputElement>('input[data-show-hidden]').element
    expect(filter.checked).toBe(true)
    expect(document.activeElement).toBe(filter)
    expect(wrapper.findAll('[data-project-row]')).toHaveLength(1)
    expect(wrapper.get('.project-name').attributes('disabled')).toBeDefined()
    await wrapper.get('[data-show-hidden]').setValue(false)
    expect(wrapper.findAll('[data-project-row]')).toHaveLength(0)
  })

  // 固定和重命名通过统一状态写入，树和列表在同一响应之后更新。
  it('Projects_PinRenameRealState_007', async () => {
    useAppStore().cachedProjects = [{ path: 'C:/work/desk', name: 'Desk' }]
    let saved = { pinnedProjects: [] as string[], archivedSessions: {}, displayNames: {} as Record<string, string> }
    mockIPC((command, payload) => {
      if (command === 'get_app_config') return { language: 'en', terminalTheme: 'cc-box-light', hiddenProjects: [], claudeEnvVars: { TEST: 'x' } }
      if (command === 'get_projects') return []
      if (command === 'cli_list_projects') return { revision: '0', projects: [] }
      if (command === 'get_projects_state') return saved
      if (command === 'pin_project') { saved = { ...saved, pinnedProjects: [(payload as any).path] }; return saved }
      if (command === 'set_display_name') { saved = { ...saved, displayNames: { 'c:/work/desk': (payload as any).alias } }; return saved }
      return undefined
    })
    const wrapper = render(); await flushPromises()
    await wrapper.get('[data-project-overflow]').trigger('click'); await flushPromises()
    document.querySelector<HTMLElement>('[data-item-id="pin"]')!.click(); await flushPromises()
    expect(useProjectsStateStore().pinnedProjects).toEqual(['C:/work/desk'])
    expect(wrapper.find('.project-pinned').exists()).toBe(true)
    await wrapper.get('[data-project-overflow]').trigger('click'); await flushPromises()
    document.querySelector<HTMLElement>('[data-item-id="rename"]')!.click(); await flushPromises()
    const input = document.querySelector<HTMLInputElement>('[role="dialog"] input')!; input.value = '开发工作'; input.dispatchEvent(new Event('input', { bubbles: true }))
    document.querySelector<HTMLElement>('[data-confirm-project-rename]')!.click(); await flushPromises()
    expect(wrapper.get('.project-name').text()).toBe('开发工作')
    expect(document.querySelector('[role="dialog"]')).toBeNull()
  })
  it.each([
    ['Enter', { isComposing: true }],
    ['Enter', { keyCode: 229 }],
    ['Escape', { isComposing: true }],
    ['Escape', { keyCode: 229 }],
  ] as const)('leaves project rename open for IME %s (%j)', async (key, composition) => {
    useAppStore().cachedProjects = [{ path: 'C:/work/desk', name: 'Desk' }]
    const setDisplayName = vi.fn()
    mockIPC((command, payload) => {
      if (command === 'get_app_config') return { language: 'en', terminalTheme: 'cc-box-light', hiddenProjects: [], claudeEnvVars: { TEST: 'x' } }
      if (command === 'get_projects_state') return { pinnedProjects: [], archivedSessions: {}, displayNames: {} }
      if (command === 'set_display_name') {
        setDisplayName(payload)
        return { pinnedProjects: [], archivedSessions: {}, displayNames: { 'c:/work/desk': 'Complete alias' } }
      }
      if (command === 'get_projects') return []
      if (command === 'cli_list_projects') return { revision: '0', projects: [] }
      return undefined
    })
    const wrapper = render(); await flushPromises()
    await wrapper.get('[data-project-overflow]').trigger('click'); await flushPromises()
    document.querySelector<HTMLElement>('[data-item-id="rename"]')!.click(); await flushPromises()
    const input = document.querySelector<HTMLInputElement>('[role="dialog"] input')!
    input.value = 'Partial alias'
    input.dispatchEvent(new Event('input', { bubbles: true }))
    const composing = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...composition })
    input.dispatchEvent(composing)
    await flushPromises()
    expect(setDisplayName).not.toHaveBeenCalled()
    expect(document.querySelector('[role="dialog"] input')).toBe(input)
    expect(composing.defaultPrevented).toBe(false)
    input.value = 'Complete alias'
    input.dispatchEvent(new Event('input', { bubbles: true }))
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))
    await flushPromises()
    expect(setDisplayName).toHaveBeenCalledTimes(1)
    expect(wrapper.get('.project-name').text()).toBe('Complete alias')
    expect(document.querySelector('[role="dialog"]')).toBeNull()
  })

  // 隐藏页面不能保留菜单焦点，目录行的新建入口进入现有统一创建流程。
  it('Projects_NewSessionAndInactiveMenu_008', async () => {
    useAppStore().cachedProjects = [{ path: 'C:/work/desk', name: 'Desk' }]
    const wrapper = render(); await flushPromises()
    await wrapper.get('[data-project-overflow]').trigger('click'); await flushPromises()
    useShellStore().navigate('settings'); await flushPromises()
    expect(document.querySelector('[role="menu"]')).toBeNull()
    useShellStore().navigate('projects'); await flushPromises()
    await wrapper.get('[data-project-overflow]').trigger('click'); await flushPromises()
    document.querySelector<HTMLElement>('[data-item-id="new-session"]')!.click(); await flushPromises()
    expect(useShellStore().section).toBe('workspace')
    expect(useShellStore().pendingRequest).toMatchObject({ kind: 'new-session', project: { projectPath: 'C:/work/desk' } })
  })

  it('closes the project menu when its pointer trigger is clicked twice and still switches rows', async () => {
    useAppStore().cachedProjects = [{ path: 'C:/work/desk', name: 'Desk' }, { path: 'C:/work/other', name: 'Other' }]
    const wrapper = render(); await flushPromises()
    const [first, second] = wrapper.findAll('[data-project-overflow]')
    async function pointerClick(trigger: typeof first) {
      await trigger.trigger('pointerdown')
      await trigger.trigger('click')
      await flushPromises()
    }
    await pointerClick(first)
    expect(first.attributes('aria-expanded')).toBe('true')
    await pointerClick(first)
    expect(first.attributes('aria-expanded')).toBe('false')
    expect(document.querySelector('[role="menu"]')).toBeNull()
    await pointerClick(first)
    await pointerClick(second)
    expect(first.attributes('aria-expanded')).toBe('false')
    expect(second.attributes('aria-expanded')).toBe('true')
    expect(document.querySelectorAll('[role="menu"]')).toHaveLength(1)
  })

  it('keeps the project menu open while scrolling its own options, but closes on outside scroll', async () => {
    useAppStore().cachedProjects = [{ path: 'C:/work/desk', name: 'Desk' }]
    const wrapper = render(); await flushPromises()
    const trigger = wrapper.get('[data-project-overflow]')
    await trigger.trigger('click'); await flushPromises()
    const menu = document.querySelector('[role="menu"]')!
    menu.dispatchEvent(new Event('scroll'))
    await flushPromises()
    expect(document.querySelector('[role="menu"]')).toBe(menu)
    expect(trigger.attributes('aria-expanded')).toBe('true')
    window.dispatchEvent(new Event('scroll'))
    await flushPromises()
    expect(document.querySelector('[role="menu"]')).toBeNull()
    expect(trigger.attributes('aria-expanded')).toBe('false')
  })

  // 行尾菜单脱离滚动列表，不被最后一行或长路径的裁剪边界遮住。
  it('Projects_MenuEscapesScrollClip_009', async () => {
    useAppStore().cachedProjects = [{ path: 'C:/work/desk', name: 'Desk' }]
    const wrapper = render(); await flushPromises()
    await wrapper.get('[data-project-overflow]').trigger('click'); await flushPromises()
    const menu = document.querySelector<HTMLElement>('[role="menu"]')!
    expect(menu.closest('.projects-list')).toBeNull()
    expect(menu.style.position).toBe('fixed')
  })

  // 仅剩归档的项目移除后，不会被树的归档项目壳重新加入常规列表。
  it('Projects_RemoveHidesArchivedShell_010', async () => {
    let hidden: string[] = []
    const catalog = useUnifiedSessionsStore()
    catalog.sessions = [{ id: 'archived', projectKey: 'c:/work/desk', projectPath: 'C:/work/desk', cli: 'codex', runtime: 'native-cli', title: 'Archive', processState: 'stopped', attentionState: 'none', lastActivityAt: 1, archived: true, resumable: true, adapterSessionId: 'history' }]
    mockIPC((command, payload) => {
      if (command === 'get_app_config') return { language: 'en', terminalTheme: 'cc-box-light', hiddenProjects: hidden, claudeEnvVars: { TEST: 'x' } }
      if (command === 'update_app_config' && (payload as any).updates.hiddenProjects) hidden = (payload as any).updates.hiddenProjects
      if (command === 'get_projects') return []
      if (command === 'cli_list_projects') return { revision: '0', projects: [] }
      if (command === 'get_projects_state') return { pinnedProjects: [], archivedSessions: {} }
      return undefined
    })
    const wrapper = render(); await flushPromises()
    const management = useProjectManagementStore()
    management.beginRemove({ projectKey: 'c:/work/desk', projectPath: 'C:/work/desk' }); await management.remove(); await flushPromises()
    useShellStore().navigate('workspace'); await flushPromises()
    expect(wrapper.findAll('.project-node')).toHaveLength(0)
    expect(catalog.sessions[0].archived).toBe(true)
  })

})
