import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { mount, flushPromises, type VueWrapper } from '@vue/test-utils'
import { createI18n } from 'vue-i18n'
import { createPinia, setActivePinia } from 'pinia'
import { nextTick } from 'vue'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import en from '@/i18n/locales/en'
import zh from '@/i18n/locales/zh'
import ProjectNode from '@/components/sessions/ProjectNode.vue'
import SessionsPanel from '@/components/sessions/SessionsPanel.vue'
import ArchivedSessionsDrawer from '@/components/sessions/ArchivedSessionsDrawer.vue'
import SessionItem from '@/components/sessions/SessionItem.vue'
import SidebarPanel from '@/components/sidebar/SidebarPanel.vue'
import { useUnifiedSessionsStore } from '@/stores/unifiedSessions'
import { useProjectsStateStore } from '@/stores/projectsState'
import type { SessionAdapter, UnifiedProjectGroup, UnifiedSession } from '@/types/unifiedSession'

const now = new Date(2026, 8, 30, 9, 0).getTime()
function session(extra: Partial<UnifiedSession> = {}): UnifiedSession {
  return { id: 'claude-1', renameAvailable: true, projectKey: '/work/game', projectPath: '/work/game', cli: 'claude',
    runtime: 'legacy-claude', title: 'Claude work', processState: 'running', attentionState: 'none',
    lastActivityAt: now - 60_000, archived: false, opened: true, resumable: true, adapterSessionId: 'adapter-1', ...extra }
}
function group(sessions = [session()], extra: Partial<UnifiedProjectGroup> = {}): UnifiedProjectGroup {
  return { projectKey: '/work/game', projectPath: '/work/game', name: 'Game', sessions,
    pinned: false, hidden: false, runningCount: sessions.filter(s => s.processState === 'running').length,
    needsUserCount: sessions.filter(s => s.attentionState === 'needs-user').length, lastActivityAt: now, ...extra }
}
const mounted: VueWrapper[] = []
let i18n: ReturnType<typeof createI18n>
beforeEach(() => {
  localStorage.setItem('cc-desk-cli-support-v1', JSON.stringify({ claude: true, codex: true }))
  vi.useFakeTimers(); vi.setSystemTime(now)
  setActivePinia(createPinia())
  useProjectsStateStore().loaded = true
  i18n = createI18n({ legacy: false, locale: 'en', fallbackLocale: 'en', messages: { en, zh } })
})
afterEach(() => {
  mounted.splice(0).forEach(w => w.unmount())
  document.body.innerHTML = ''
  document.head.querySelectorAll('[data-test-project-tree]').forEach(style => style.remove())
  vi.useRealTimers(); vi.restoreAllMocks()
})
function node(project = group(), props: Record<string, unknown> = {}) {
  const wrapper = mount(ProjectNode, { attachTo: document.body, props: { project, expanded: true, ...props }, global: { plugins: [i18n] } })
  mounted.push(wrapper); return wrapper
}
function panel(props: Record<string, unknown> = {}) {
  const wrapper = mount(SessionsPanel, { attachTo: document.body, props, global: { plugins: [i18n] } })
  mounted.push(wrapper); return wrapper
}
async function selectMenu(id: string) {
  await nextTick()
  document.querySelector<HTMLElement>(`[data-item-id="${id}"]`)!.click()
  await nextTick()
}
function rules(file: string) {
  const source = readFileSync(resolve(file), 'utf8')
  const style = document.createElement('style'); style.dataset.testProjectTree = ''
  style.textContent = source.match(/<style[^>]*>([\s\S]*?)<\/style>/)![1]
  document.head.append(style)
  return Array.from(style.sheet!.cssRules).filter((rule): rule is CSSStyleRule => rule instanceof CSSStyleRule)
}

describe('Unified project session tree', () => {
  it('Tree_FoldedProjectShowsUnreadReplyReceipt_026', async () => {
    const unread = session({ runtime: 'native-cli', processState: 'stopped', activityState: 'unknown',
      observationNotice: { recent: null, unreadReplyEnd: { kind: 'reply-ended', eventId: 'reply', runId: 'run', generation: 1, receivedAt: 1 } } })
    const wrapper = node(group([unread]), { expanded: false })
    expect(wrapper.get('[data-project-attention]').attributes('data-status-kind')).toBe('unread-reply')
    expect(wrapper.get('[data-project-attention]').attributes('aria-label')).toBe('Unread replies: 1')
    await wrapper.setProps({ project: group([{ ...unread, observationNotice: { recent: null, unreadReplyEnd: null } }]) })
    expect(wrapper.find('[data-project-attention]').exists()).toBe(false)
  })
  // 创建序冻结：关闭后的历史身份替换是新增行，按其首见活动时间插入；行序此后稳定。
  it('Tree_CloseRefreshesSnapshot_024', async () => {
    const closing = session({ id: 'legacy-tab:closing', adapterSessionId: 'closing', nativeSessionId: 'same-session', lastActivityAt: 20 })
    const recent = session({ id: 'recent', opened: false, lastActivityAt: 40 })
    const old = session({ id: 'old', opened: false, lastActivityAt: 1 })
    let rows = [closing, recent, old]
    const catalog = useUnifiedSessionsStore()
    catalog.configureAdapters([{ runtime: 'legacy-claude', listSessions: async () => rows,
      captureOwnership: () => () => true, activateSession: async () => {},
      closeSession: async () => { rows = [recent, old, { ...closing, id: 'legacy-history:same-session', adapterSessionId: 'same-session', opened: false, processState: 'stopped', lastActivityAt: 100 }] },
    } as unknown as SessionAdapter])
    await catalog.refresh()
    const wrapper = panel({ currentProjectPath: '/work/game', loading: false })
    await wrapper.get('.project-main').trigger('click')
    const order = () => wrapper.findAll('[data-session-row]').map(row => row.attributes('data-session-row'))
    expect(order()).toEqual(['recent', 'legacy-tab:closing', 'old'])
    await catalog.closeSession(closing.id); await nextTick()
    expect(order()).toEqual(['legacy-history:same-session', 'recent', 'old'])
    await wrapper.get('button[aria-label="Refresh sessions"]').trigger('click')
    expect(order()).toEqual(['legacy-history:same-session', 'recent', 'old'])
    rows = rows.map(row => row.id === 'old' ? { ...row, lastActivityAt: 1000 } : row)
    await catalog.refresh(); await nextTick()
    expect(order()).toEqual(['legacy-history:same-session', 'recent', 'old'])
  })

  // 活动只更新时间，不移动已存在行；刷新采用最新快照并保留选择。
  it('Tree_ActivitySnapshot_023', async () => {
    let rows = [session({ id: 'a', lastActivityAt: 20, opened: true }), session({ id: 'b', lastActivityAt: 40, opened: true })]
    const wrapper = panel({ projectGroups: [group(rows)], selectedId: 'a', currentProjectPath: '/work/game', loading: false })
    await wrapper.get('.project-main').trigger('click')
    const order = () => wrapper.findAll('[data-session-row]').map(row => row.attributes('data-session-row'))
    expect(order()).toEqual(['b', 'a'])
    rows = [ { ...rows[0], lastActivityAt: 90, activityState: 'working' }, { ...rows[1], lastActivityAt: 60, attentionKind: 'completed' } ]
    await wrapper.setProps({ projectGroups: [group(rows)], selectedId: 'b' })
    expect(order()).toEqual(['b', 'a'])
    await wrapper.get('button[aria-label="Refresh sessions"]').trigger('click')
    await wrapper.setProps({ loading: true })
    await wrapper.setProps({ projectGroups: [group(rows.map(row => row.id === 'b' ? { ...row, lastActivityAt: 100 } : row))], loading: false })
    expect(order()).toEqual(['b', 'a'])
    expect(wrapper.get('[data-session-row="b"]').attributes('aria-selected')).toBe('true')
    expect(wrapper.emitted('activate')).toBeUndefined()
    expect(wrapper.emitted('refresh')).toHaveLength(1)
  })

  // 重启（卸载重挂）后创建序不得重置：行位置由 CLI 会话创建时间决定，不因
  // CLI 侧后续活动改变——否则用户每次启动看到的顺序都不同，感知为「自动排序」。
  it('Tree_RemountKeepsCreationOrder_027', async () => {
    const first = panel({ projectGroups: [group([
      session({ id: 'old', opened: false, processState: 'stopped', createdAt: 5, lastActivityAt: 10 }),
      session({ id: 'recent', opened: false, processState: 'stopped', createdAt: 20, lastActivityAt: 40 }),
    ]), ], currentProjectPath: '/work/game', loading: false })
    await first.get('.project-main').trigger('click')
    const order = () => first.findAll('[data-session-row]').map(row => row.attributes('data-session-row'))
    expect(order()).toEqual(['recent', 'old'])
    mounted.splice(mounted.indexOf(first), 1)
    first.unmount()
    // 重启后 old 在 CLI 侧有了新活动：创建时间不变，位置必须保持。
    const second = panel({ projectGroups: [group([
      session({ id: 'old', opened: false, processState: 'stopped', createdAt: 5, lastActivityAt: 1000 }),
      session({ id: 'recent', opened: false, processState: 'stopped', createdAt: 20, lastActivityAt: 40 }),
    ]), ], currentProjectPath: '/work/game', loading: false })
    await second.get('.project-main').trigger('click')
    const orderAfter = () => second.findAll('[data-session-row]').map(row => row.attributes('data-session-row'))
    expect(orderAfter()).toEqual(['recent', 'old'])
  })

  // 已打开历史会话的来源读取失败时，adapter 会暂时回退 tab 创建时间；同一行不能跳序。
  it('Tree_CreationKeySurvivesHistoryGap_032', async () => {
    const old = session({ id: 'native-tab:old', runtime: 'native-cli', createdAt: 5, lastOpenedAt: 100 })
    const recent = session({ id: 'native-tab:recent', runtime: 'native-cli', createdAt: 20, lastOpenedAt: 20 })
    const wrapper = panel({ projectGroups: [group([old, recent])] })
    await wrapper.get('.project-main').trigger('click')
    const order = () => wrapper.findAll('[data-session-row]').map(row => row.attributes('data-session-row'))
    expect(order()).toEqual(['native-tab:recent', 'native-tab:old'])
    await wrapper.setProps({ projectGroups: [group([{ ...old, createdAt: 100 }, recent])] })
    expect(order()).toEqual(['native-tab:recent', 'native-tab:old'])
    await wrapper.setProps({ projectGroups: [group([old, recent])] })
    expect(order()).toEqual(['native-tab:recent', 'native-tab:old'])
  })

  // 无 CLI 创建时间的行（legacy/旧缓存）保持既有首见近似：会话内冻结不变。
  it('Tree_MissingCreationTimeFallsBackToFirstSeen_028', async () => {
    const wrapper = panel({ projectGroups: [group([
      session({ id: 'old', opened: false, processState: 'stopped', lastActivityAt: 10 }),
      session({ id: 'recent', opened: false, processState: 'stopped', lastActivityAt: 40 }),
    ]), ], currentProjectPath: '/work/game', loading: false })
    await wrapper.get('.project-main').trigger('click')
    const order = () => wrapper.findAll('[data-session-row]').map(row => row.attributes('data-session-row'))
    expect(order()).toEqual(['recent', 'old'])
    await wrapper.setProps({ projectGroups: [group([
      session({ id: 'old', opened: false, processState: 'stopped', lastActivityAt: 1000 }),
      session({ id: 'recent', opened: false, processState: 'stopped', lastActivityAt: 40 }),
    ]), ] })
    expect(order()).toEqual(['recent', 'old'])
  })

  // 创建序倒序（同键按精确 ID 破平）；已存在行不随后续活动或刷新移动。
  it('Tree_DiscoveredHistoryAndTies_025', async () => {
    const a = session({ id: 'a', lastActivityAt: 20, lastOpenedAt: 1 })
    const b = session({ id: 'b', lastActivityAt: 20, lastOpenedAt: 2 })
    const wrapper = panel({ projectGroups: [group([b, a])] })
    await wrapper.get('.project-main').trigger('click')
    const order = () => wrapper.findAll('[data-session-row]').map(row => row.attributes('data-session-row'))
    expect(order()).toEqual(['b', 'a'])
    const old = session({ id: 'old', opened: false, processState: 'stopped', lastActivityAt: 10 })
    await wrapper.setProps({ projectGroups: [group([old, b, a])] })
    expect(order()).toEqual(['old', 'b', 'a'])
    await wrapper.setProps({ projectGroups: [group([a, b, { ...old, lastActivityAt: 1000 }])] })
    expect(order()).toEqual(['old', 'b', 'a'])
    await wrapper.get('button[aria-label="Refresh sessions"]').trigger('click')
    // 创建序键首见即冻结：刷新与后续活动都不改变已存在行位置。
    expect(order()).toEqual(['old', 'b', 'a'])
  })

  // 新行按创建序插入，已存在行位置冻结；项目重新进入或恢复活跃不重取快照。
  it('Tree_EntryCreateRestore_024', async () => {
    const a = session({ id: 'a', lastActivityAt: 20, lastOpenedAt: 10, opened: true })
    const b = session({ id: 'b', lastActivityAt: 40, lastOpenedAt: 15, opened: true })
    const restored = session({ id: 'd', opened: false, processState: 'stopped', lastOpenedAt: 70, lastActivityAt: 2 })
    const wrapper = panel({ projectGroups: [group([a, b])], currentProjectPath: '/work/game', archivedSessions: [{ ...restored, archived: true }] })
    await wrapper.get('.project-main').trigger('click')
    const order = () => wrapper.findAll('[data-session-row]').map(row => row.attributes('data-session-row'))
    expect(order()).toEqual(['b', 'a'])
    const created = session({ id: 'c', lastActivityAt: 1, lastOpenedAt: 50, processState: 'starting' })
    await wrapper.setProps({ projectGroups: [group([a, b, created])] })
    expect(order()).toEqual(['c', 'b', 'a'])
    // 已存在行的打开时间变化不再触发重排：创建序键保持不变。
    await wrapper.setProps({ projectGroups: [group([{ ...a, lastOpenedAt: 60 }, b, created])] })
    expect(order()).toEqual(['c', 'b', 'a'])
    await wrapper.setProps({ projectGroups: [group([{ ...a, processState: 'running', lastOpenedAt: 60 }, b, created, restored])], archivedSessions: [] })
    expect(order()).toEqual(['c', 'b', 'a', 'd'])
    await wrapper.setProps({ active: false })
    await wrapper.setProps({ active: true })
    expect(order()).toEqual(['c', 'b', 'a', 'd'])
    await wrapper.setProps({ currentProjectPath: '/other' })
    await wrapper.setProps({ projectGroups: [group([{ ...a, lastActivityAt: 80 }, b, created, restored])], currentProjectPath: '/work/game' })
    expect(order()).toEqual(['c', 'b', 'a', 'd'])
  })

  // 项目内按 CLI 类型聚类排序（claude 在前、codex 在后），组内保持创建序倒序；多 CLI 才渲染组头。
  it('Tree_GroupByCliType_026', async () => {
    const claudeOld = session({ id: 'cc-old', cli: 'claude', runtime: 'legacy-claude', lastOpenedAt: 1, opened: false, processState: 'stopped' })
    const claudeNew = session({ id: 'cc-new', cli: 'claude', runtime: 'legacy-claude', lastOpenedAt: 9, opened: false, processState: 'stopped' })
    const codexOpen = session({ id: 'cx-open', cli: 'codex', runtime: 'native-cli', lastOpenedAt: 5, opened: true })
    const wrapper = panel({ projectGroups: [group([claudeOld, codexOpen, claudeNew])] })
    await wrapper.get('.project-main').trigger('click')
    expect(wrapper.findAll('[data-cli-group]').map(group => group.attributes('data-cli-group'))).toEqual(['claude', 'codex'])
    expect(wrapper.findAll('[data-cli-group-header]').map(header => header.attributes('data-cli-group-header'))).toEqual(['claude', 'codex'])
    const order = () => wrapper.findAll('[data-session-row]').map(row => row.attributes('data-session-row'))
    expect(order()).toEqual(['cc-new', 'cc-old', 'cx-open'])
    // 单 CLI 项目：组头消失，行仍然渲染，位置不变。
    await wrapper.setProps({ projectGroups: [group([claudeOld, claudeNew])] })
    expect(wrapper.findAll('[data-cli-group]')).toHaveLength(1)
    expect(wrapper.find('[data-cli-group-header]').exists()).toBe(false)
    expect(order()).toEqual(['cc-new', 'cc-old'])
  })

  // 组头不参与树导航：DOM 里夹在两行之间的组头不是 ↑↓ 的下一站。
  it('Tree_CliHeaderSkippedByArrowNavigation_027', async () => {
    const claude = session({ id: 'cc', cli: 'claude' })
    const codex = session({ id: 'cx', cli: 'codex', runtime: 'native-cli' })
    const wrapper = panel({ projectGroups: [group([claude, codex])] })
    await wrapper.get('.project-main').trigger('click')
    // 用一次真实 DOM 遍历钉住夹层顺序：项目行 → claude 组头 → cc 行 → codex 组头 → cx 行。
    // wrapper.element 是 VueNode<Element>（带调用签名的交叉类型），不能直接带泛型调用 querySelectorAll。
    const nodes = [...wrapper.element.querySelectorAll('.project-row, [data-cli-group-header], [data-session-row]')] as HTMLElement[]
    expect(nodes.map(node => node.dataset.sessionRow ?? node.dataset.cliGroupHeader ?? `project:${node.dataset.projectKey}`))
      .toEqual(['project:/work/game', 'claude', 'cc', 'codex', 'cx'])
    // 焦点从 claude 组的行往下：下一站是下一组的会话行，跳过中间那个 codex 组头。
    const first = wrapper.get('[data-session-row="cc"]')
    const next = wrapper.get('[data-session-row="cx"]')
    ;(first.element as HTMLElement).focus()
    await first.trigger('keydown', { key: 'ArrowDown' })
    expect(document.activeElement).toBe(next.element)
    // 焦点已在组头上时 ↓ 早退（`:164` 的 closest('button')），焦点不被树导航接管。
    const header = wrapper.get('[data-cli-group-header="codex"]')
    ;(header.element as HTMLElement).focus()
    await header.trigger('keydown', { key: 'ArrowDown' })
    expect(document.activeElement).toBe(header.element)
  })

  // v-show 保留隐藏行的 DOM，双向导航仍须越过折叠组到下一个可见项目/会话。
  it.each(['ArrowDown', 'ArrowUp'])('Tree_CollapsedCliSkippedByArrowNavigation_031 %s', async key => {
    const nextProject = group([], { projectKey: '/work/tools', projectPath: '/work/tools', name: 'Tools' })
    const wrapper = panel({ projectGroups: [group([
      session({ id: 'cc', cli: 'claude' }),
      session({ id: 'cx', cli: 'codex', runtime: 'native-cli' }),
    ]), nextProject] })
    await wrapper.get('.project-main').trigger('click')
    await wrapper.get('[data-cli-group-header="codex"]').trigger('click')
    expect(wrapper.get('[data-session-row="cx"]').isVisible()).toBe(false)
    const claude = wrapper.get('[data-session-row="cc"]')
    const tools = wrapper.get('[data-project-key="/work/tools"]')
    const [from, to] = key === 'ArrowDown' ? [claude, tools] : [tools, claude]
    ;(from.element as HTMLElement).focus()
    await from.trigger('keydown', { key })
    expect(document.activeElement).toBe(to.element)
    await wrapper.get('[data-cli-group-header="codex"]').trigger('click')
    ;(from.element as HTMLElement).focus()
    await from.trigger('keydown', { key })
    expect(document.activeElement).toBe(wrapper.get('[data-session-row="cx"]').element)
  })

  // 折叠状态由面板独占，catalog 重投影不改变它；键与 expandedKeys 同层同语义。
  // closest 的泛型参数是必须的：element 是 Element，不带泛型拿不到 .style（TS2339）。
  it('CliGroup_CollapseStateSurvivesRefresh_028', async () => {
    const claude = session({ id: 'cc', cli: 'claude' })
    const codex = session({ id: 'cx', cli: 'codex', runtime: 'native-cli' })
    const wrapper = panel({ projectGroups: [group([claude, codex])] })
    // element 是 Element，closest 不带泛型也只返回 Element；必须显式指定泛型才能读 .style。
    const display = (id: string) => wrapper.get(`[data-session-row="${id}"]`).element.closest<HTMLElement>('.session-list')!.style.display
    await wrapper.get('.project-main').trigger('click')
    expect(display('cx')).not.toBe('none')
    await wrapper.get('[data-cli-group-header="codex"]').trigger('click')
    expect(display('cx')).toBe('none')
    // 行未卸载：折叠后仍能在 DOM 里找到。
    expect(wrapper.findAll('[data-session-row]')).toHaveLength(2)
    await wrapper.setProps({ projectGroups: [group([{ ...claude, lastActivityAt: now }, { ...codex, lastActivityAt: now }])] })
    expect(display('cx')).toBe('none')
    await wrapper.get('[data-cli-group-header="codex"]').trigger('click')
    expect(display('cx')).not.toBe('none')
  })

  // 搜索期间组头保留但禁用，本组行强制可见；清空搜索后恢复用户折叠状态。
  // 注意搜索词必须匹配项目名（而非只匹配一个 CLI 组的标题），否则项目只剩一组、
  // 组头会按设计消失——那是另一条边界，由 Tree_GroupByCliType_026 覆盖。
  it('CliGroup_SearchForcesExpandAndDisables_029', async () => {
    const claude = session({ id: 'cc', cli: 'claude', title: 'Claude work' })
    const codex = session({ id: 'cx', cli: 'codex', runtime: 'native-cli', title: 'Codex work' })
    const wrapper = panel({ projectGroups: [group([claude, codex])] })
    await wrapper.get('.project-main').trigger('click')
    await wrapper.get('[data-cli-group-header="codex"]').trigger('click')
    expect(wrapper.get('[data-cli-group-header="codex"]').attributes('aria-expanded')).toBe('false')
    await wrapper.get('.search-input').setValue('game')
    expect(wrapper.findAll('[data-cli-group-header]')).toHaveLength(2)
    const header = wrapper.get('[data-cli-group-header="codex"]')
    expect(header.attributes('aria-expanded')).toBe('true')
    expect((header.element as HTMLButtonElement).disabled).toBe(true)
    expect(wrapper.get('[data-session-row="cx"]').element.closest<HTMLElement>('.session-list')!.style.display).not.toBe('none')
    await wrapper.get('.search-input').setValue('')
    expect(wrapper.get('[data-cli-group-header="codex"]').attributes('aria-expanded')).toBe('false')
  })

  // 组内有待提交的改名草稿时强制展开，F2 编辑框不会落在隐藏组里。
  it('CliGroup_RenameDraftForcesExpand_030', async () => {
    const claude = session({ id: 'cc', cli: 'claude' })
    const codex = session({ id: 'cx', cli: 'codex', runtime: 'native-cli' })
    const wrapper = panel({ projectGroups: [group([claude, codex])] })
    await wrapper.get('.project-main').trigger('click')
    await wrapper.get('[data-cli-group-header="codex"]').trigger('click')
    await wrapper.setProps({ projectGroups: [group([claude, { ...codex, renameState: 'editing' as const }])] })
    const header = wrapper.get('[data-cli-group-header="codex"]')
    expect(header.attributes('aria-expanded')).toBe('true')
    expect((header.element as HTMLButtonElement).disabled).toBe(true)
    expect(wrapper.get('[data-session-row="cx"]').element.closest<HTMLElement>('.session-list')!.style.display).not.toBe('none')
  })

  // 快捷新建必须同步展开目标 CLI 组：折叠时新建/失败行不可见，取消与重试入口随之隐藏。
  it('CliGroup_QuickNewExpandsCollapsedGroup_033', async () => {
    const claude = session({ id: 'cc', cli: 'claude' })
    const codex = session({ id: 'cx', cli: 'codex', runtime: 'native-cli' })
    const wrapper = panel({ projectGroups: [group([claude, codex])] })
    await wrapper.get('.project-main').trigger('click')
    await wrapper.get('[data-cli-group-header="codex"]').trigger('click')
    expect(wrapper.get('[data-cli-group-header="codex"]').attributes('aria-expanded')).toBe('false')
    await wrapper.get('[data-project-quick-action]').trigger('click')
    await selectMenu('codex')
    expect(wrapper.get('[data-cli-group-header="codex"]').attributes('aria-expanded')).toBe('true')
    expect(wrapper.get('[data-session-row="cx"]').element.closest<HTMLElement>('.session-list')!.style.display).not.toBe('none')
  })

  // 普通项目与仅归档项目统一按名称排序，活动刷新和来源顺序不会移动项目行。
  it('StableProjectOrder_PanelAndArchive_001', async () => {
    const groups = [
      group([], { projectKey: '/zulu', projectPath: '/zulu', name: 'Zulu', lastActivityAt: 100 }),
      group([], { projectKey: '/alpha', projectPath: '/alpha', name: 'Alpha', lastActivityAt: 1 }),
      group([], { projectKey: '/omega', projectPath: '/omega', name: 'Omega', pinned: true, lastActivityAt: 0 }),
    ]
    const archived = session({ id: 'archived-beta', projectKey: '/beta', projectPath: '/beta', archived: true, lastActivityAt: 10 })
    useProjectsStateStore().displayNames.set('/beta', 'Beta saved')
    const wrapper = panel({ projectGroups: groups, archivedSessions: [archived] })
    const order = () => wrapper.findAll('.project-row').map(row => row.attributes('data-project-key'))
    expect(order()).toEqual(['/omega', '/alpha', '/beta', '/zulu'])
    await wrapper.setProps({ projectGroups: [...groups].reverse().map(value => ({ ...value, lastActivityAt: value.projectKey === '/alpha' ? 1000 : 0 })) })
    expect(order()).toEqual(['/omega', '/alpha', '/beta', '/zulu'])
  })

  // The normal App's F2 reveal is owned by the catalog, including across actual adapter refreshes.
  it.each(['collapsed', 'filtered'])('Tree_ExternalRenameDraftRefresh_016: %s', async mode => {
    const store = useUnifiedSessionsStore()
    const original = session({ renameState: 'idle' })
    store.configureAdapters([{ runtime: 'legacy-claude', listSessions: vi.fn(async () => [{ ...original }]) } as unknown as SessionAdapter])
    await store.refresh()
    store.activeSessionId = original.id
    const wrapper = panel()
    if (mode === 'filtered') await wrapper.get('.search-input').setValue('unmatched query')
    expect(wrapper.find('[data-session-row]').exists()).toBe(false)
    store.beginRename(original.id)
    await flushPromises()
    await wrapper.get('[data-session-row] input').setValue('My unsaved draft')
    await store.refresh(); await flushPromises()
    expect(wrapper.find('[data-session-row] input').exists()).toBe(true)
    expect((wrapper.get('[data-session-row] input').element as HTMLInputElement).value).toBe('My unsaved draft')
    store.cancelRename(original.id)
    await flushPromises()
    expect(wrapper.find('[data-session-row]').exists()).toBe(false)
    await store.refresh(); await flushPromises()
    expect(wrapper.find('[data-session-row]').exists()).toBe(false)
    if (mode === 'filtered') expect((wrapper.get('.search-input').element as HTMLInputElement).value).toBe('unmatched query')
  })

  it('Tree_RenameSourceInvalidation_017', async () => {
    const store = useUnifiedSessionsStore()
    let original = session({ renameState: 'idle' })
    store.configureAdapters([{ runtime: 'legacy-claude', listSessions: vi.fn(async () => [{ ...original }]) } as unknown as SessionAdapter])
    await store.refresh()
    store.activeSessionId = original.id
    const wrapper = panel()
    await wrapper.get('.project-main').trigger('click')
    store.beginRename(original.id); await flushPromises()
    await wrapper.get('[data-session-row] input').setValue('Old source draft')
    original = { ...original, adapterSessionId: 'replacement-source', title: 'Replacement source' }
    await store.refresh(); await flushPromises()
    expect(wrapper.find('[data-session-row] input').exists()).toBe(false)
    expect(wrapper.get('[data-session-row]').text()).toContain('Replacement source')
    store.beginRename(original.id); await flushPromises()
    expect((wrapper.get('[data-session-row] input').element as HTMLInputElement).value).toBe('Replacement source')
    store.cancelRename(original.id); await flushPromises()
    expect(wrapper.find('[data-session-row] input').exists()).toBe(false)
  })

  // Migrating ProjectNode's props is what makes mixed runtime sessions render once under their project.
  it('Tree_MixedCliSessions_001', async () => {
    const codex = session({ id: 'codex-1', cli: 'codex', runtime: 'native-cli', title: 'Codex work' })
    const wrapper = node(group([session(), codex]), { selectedId: codex.id })
    const rows = wrapper.findAllComponents(SessionItem)
    expect(rows).toHaveLength(2)
    expect(wrapper.get('.session-list').element.parentElement!.closest('[role="treeitem"]')).toBe(wrapper.element)
    expect(rows.map(r => r.get('.session-app-icon').attributes('aria-label')!.split(';')[0])).toEqual(['Claude Code', 'Codex CLI'])
    expect(rows[1].classes('active')).toBe(true)
    await rows[1].trigger('click')
    expect(wrapper.emitted('activate')).toEqual([[codex.id]])
    expect(wrapper.text()).not.toMatch(/Native|Legacy|Profile|Running/)
  })

  // Collapsed attention comes from unified project counts, not the legacy PTY attention store.
  it('Tree_CollapseAttention_002', async () => {
    const wrapper = node(group([session({ attentionState: 'needs-user' })]), { expanded: false })
    expect(wrapper.findAllComponents(SessionItem)).toHaveLength(0)
    expect(wrapper.get('[data-project-attention]').attributes('aria-label')).toBe('Needs your reply: 1')
    ;(wrapper.get('.project-main').element as HTMLElement).focus()
    await wrapper.get('.project-main').trigger('keydown', { key: 'Enter' })
    expect(wrapper.emitted('toggle-expand')).toEqual([['/work/game']])
    await wrapper.setProps({ expanded: true })
    expect(wrapper.find('[data-project-attention]').exists()).toBe(false)
  })

  // 展开按钮保留可访问名称、原生键盘语义和展开状态，悬浮与聚焦不弹出说明。
  it.each([false, true])('Tree_ToggleWithoutTooltip_018: %s', async expanded => {
    const wrapper = node(group(), { expanded })
    const toggle = wrapper.get('button.expand-arrow')
    expect(toggle.attributes('type')).toBe('button')
    expect(toggle.attributes('aria-label')).toBe(expanded ? 'Collapse' : 'Expand')
    expect(toggle.attributes('aria-expanded')).toBe(String(expanded))
    expect(toggle.attributes('title')).toBeUndefined()
    ;(toggle.element as HTMLButtonElement).focus()
    await nextTick()
    expect(document.activeElement).toBe(toggle.element)
    expect(document.querySelector('[role="tooltip"]')).toBeNull()
    await toggle.trigger('mouseenter')
    expect(document.querySelector('[role="tooltip"]')).toBeNull()
    await toggle.trigger('click')
    await toggle.trigger('mouseleave')
    expect(wrapper.emitted('toggle-expand')).toEqual([['/work/game']])
    expect(document.querySelector('[role="tooltip"]')).toBeNull()
    expect(toggle.attributes('aria-describedby')).toBeUndefined()
    await wrapper.setProps({ expanded: !expanded })
    expect(toggle.attributes('aria-expanded')).toBe(String(!expanded))
    expect(toggle.attributes('aria-label')).toBe(expanded ? 'Expand' : 'Collapse')
    await wrapper.setProps({ disableToggle: true })
    expect((toggle.element as HTMLButtonElement).disabled).toBe(true)
  })

  // 项目名也用于展开收起，悬浮、聚焦和点击均不显示路径气泡。
  it.each([false, true])('Tree_NameWithoutTooltip_019: %s', async expanded => {
    const wrapper = node(group(), { expanded })
    const name = wrapper.get('.project-main')
    expect(name.attributes('aria-label')).toBe('Game')
    expect(name.attributes('aria-expanded')).toBe(String(expanded))
    ;(name.element as HTMLElement).focus()
    await nextTick()
    expect(document.activeElement).toBe(name.element)
    expect(document.querySelector('[role="tooltip"]')).toBeNull()
    await name.trigger('mouseenter')
    expect(document.querySelector('[role="tooltip"]')).toBeNull()
    await name.trigger('click')
    await name.trigger('mouseleave')
    expect(document.querySelector('[role="tooltip"]')).toBeNull()
    expect(name.attributes('aria-describedby')).toBeUndefined()
    expect(wrapper.emitted('toggle-expand')).toEqual([['/work/game']])
    await wrapper.setProps({ expanded: !expanded })
    expect(name.attributes('aria-expanded')).toBe(String(!expanded))
  })

  // The plus is the only project quick action; all administrative actions share AppMenu.
  it('Tree_SinglePlusAndProjectMenu_003', async () => {
    const wrapper = node()
    const quick = wrapper.findAll('[data-project-quick-action]')
    expect(quick).toHaveLength(1)
    await quick[0].trigger('click'); await nextTick()
    expect(wrapper.emitted('new-session-request')).toBeUndefined()
    await selectMenu('codex')
    expect(wrapper.emitted('new-session-request')).toEqual([[{ projectKey: '/work/game', projectPath: '/work/game', intent: 'codex' }]])
    await wrapper.get('.project-overflow-trigger button').trigger('click')
    const ids = Array.from(document.querySelectorAll<HTMLElement>('[role="menuitem"]'), item => item.dataset.itemId)
    expect(ids).toEqual(['pin', 'rename', 'view-archive', 'close-project-sessions', 'open-project-directory', 'remove-project'])
    await selectMenu('pin')
    expect(wrapper.emitted('project-action')).toEqual([[{ action: 'pin', projectKey: '/work/game', projectPath: '/work/game' }]])
    await wrapper.get('.project-row').trigger('contextmenu')
    expect(Array.from(document.querySelectorAll<HTMLElement>('[role="menuitem"]'), item => item.dataset.itemId)).toEqual(ids)
    await selectMenu('remove-project')
    expect(wrapper.emitted('project-action')?.[1]).toEqual([{ action: 'remove-project', projectKey: '/work/game', projectPath: '/work/game' }])
  })

  // 运行会话不提供停止并归档，已打开结束会话保留关闭尾区及菜单归档。
  it('Tree_RunningArchiveConfirmation_004', async () => {
    const store = useUnifiedSessionsStore()
    const stop = vi.spyOn(store, 'stopSession'); const archive = vi.spyOn(store, 'archiveSession')
    const wrapper = node()
    await wrapper.get('.session-item').trigger('contextmenu')
    expect(document.querySelector('[data-item-id="archive"]')).toBeNull()
    expect(wrapper.emitted('confirmation-request')).toBeUndefined()
    expect(wrapper.emitted('menu-action')).toBeUndefined()
    expect(stop).not.toHaveBeenCalled(); expect(archive).not.toHaveBeenCalled()
    await wrapper.setProps({ project: group([session({ processState: 'stopped' })]) })
    expect(wrapper.find('[data-session-archive]').exists()).toBe(false)
    expect(wrapper.get('.session-primary-action button').attributes('aria-label')).toBe('Close')
    await wrapper.get('.session-item').trigger('contextmenu')
    await selectMenu('archive'); await nextTick()
    expect(wrapper.emitted('menu-action')).toEqual([['claude-1', 'archive']])
    expect(stop).not.toHaveBeenCalled(); expect(archive).not.toHaveBeenCalled()
  })

  it('reads no archived flags while the drawer is closed before any deletion review', async () => {
    let archiveReads = 0
    const outside = Array.from({ length: 1024 }, (_, index) => {
      const row = session({ id: 'outside-' + index, projectPath: '/work/other/' + index })
      return { ...row, get archived() { archiveReads++; return true } }
    })
    const inProject = session({ id: 'target-archive', projectPath: '/work/game/', archived: true })
    const wrapper = mount(ArchivedSessionsDrawer, { attachTo: document.body,
      props: { open: false, sessions: [], project: { projectKey: '/work/game', projectPath: '/work/game' } },
      global: { plugins: [i18n] } })
    mounted.push(wrapper)
    await wrapper.setProps({ sessions: outside })
    await wrapper.setProps({ sessions: [...outside, inProject] })
    expect(archiveReads).toBe(0)
    await wrapper.setProps({ open: true })
    expect(archiveReads).toBe(1024)
    expect(wrapper.findAllComponents(SessionItem).map(row => row.props('session').id)).toEqual([inProject.id])
    await wrapper.setProps({ open: false, sessions: [...outside] })
    expect(archiveReads).toBe(1024)
  })

  it('ArchivedRows_OpeningOrderIgnoresHistoryActivity_001', async () => {
    const rows = [session({ id: 'older-open', archived: true, lastOpenedAt: 10, lastActivityAt: 1000 }),
      session({ id: 'recent-open', archived: true, lastOpenedAt: 20, lastActivityAt: 1 })]
    const wrapper = mount(ArchivedSessionsDrawer, { attachTo: document.body,
      props: { open: true, sessions: rows }, global: { plugins: [i18n] } })
    mounted.push(wrapper)
    expect(wrapper.findAllComponents(SessionItem).map(row => row.props('session').id)).toEqual(['recent-open', 'older-open'])
    await wrapper.setProps({ sessions: rows.map(row => ({ ...row, lastActivityAt: row.id === 'older-open' ? 9000 : 0 })).reverse() })
    expect(wrapper.findAllComponents(SessionItem).map(row => row.props('session').id)).toEqual(['recent-open', 'older-open'])
  })

  // Drawer restoration uses the same unified row and retains archived index records until the caller publishes success.
  it('Tree_ArchivedDrawerRestore_005', async () => {
    const archived = session({ id: 'archived-codex', cli: 'codex', runtime: 'native-cli', processState: 'stopped', archived: true })
    const other = session({ id: 'other-archive', projectKey: '/other', projectPath: '/other', archived: true })
    const wrapper = mount(ArchivedSessionsDrawer, { attachTo: document.body,
      props: { open: true, sessions: [archived, other, session()], project: { projectKey: '/work/game', projectPath: '/work/game' } }, global: { plugins: [i18n] } })
    mounted.push(wrapper)
    await nextTick()
    const rows = wrapper.findAllComponents(SessionItem)
    expect(rows).toHaveLength(1)
    expect(rows[0].props('session')).toEqual(archived)
    await rows[0].get('.session-primary-action button').trigger('click')
    expect(wrapper.emitted('restore-request')).toEqual([[archived.id]])
    expect(rows[0].props('session').archived).toBe(true)
    await rows[0].get('.session-primary-action button').trigger('click')
    expect(wrapper.emitted('restore-request')).toEqual([[archived.id], [archived.id]])
    await wrapper.setProps({ sessions: [] })
    expect(document.querySelector('[role="dialog"]')!.textContent).toContain('No archived sessions')
  })

  // Menus in the modal drawer must stay inside its focus boundary rather than being teleported outside it.
  it.each(['pointer', 'ContextMenu', 'Shift+F10'])('Tree_DrawerMenuFocusBoundary_012 %s', async input => {
    const wrapper = mount(ArchivedSessionsDrawer, { attachTo: document.body,
      props: { open: true, sessions: [session({ archived: true, processState: 'stopped' })] }, global: { plugins: [i18n] } })
    mounted.push(wrapper)
    await nextTick(); await nextTick()
    const row = wrapper.getComponent(SessionItem)
    ;(row.element as HTMLElement).focus()
    if (input === 'pointer') await row.trigger('contextmenu')
    else await row.trigger('keydown', { key: input === 'ContextMenu' ? 'ContextMenu' : 'F10', shiftKey: input === 'Shift+F10' })
    await nextTick(); await nextTick()
    const menu = document.querySelector<HTMLElement>('[role="menu"]')!
    expect(document.querySelector('[role="dialog"]')!.contains(menu)).toBe(true)
    expect(menu.contains(document.activeElement)).toBe(true)
    document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    await nextTick()
    expect(document.querySelector('[role="menu"]')).toBeNull()
    expect(wrapper.emitted('update:open')).toBeUndefined()
    expect(document.querySelector('[role="dialog"]')).not.toBeNull()
  })

  // Normal Task 5 groups omit archived rows, but losing the final normal session must not strand its project's archive.
  it('Tree_AllArchivedProjectReachable_006', async () => {
    const store = useUnifiedSessionsStore()
    store.sessions = [session({ id: 'last-session', archived: true, processState: 'stopped' })]
    useProjectsStateStore().displayNames.set('/work/game', 'Archived game')
    expect(store.projectGroups).toHaveLength(0)
    const wrapper = panel()
    expect(wrapper.get('.project-name').text()).toBe('Archived game')
    expect(wrapper.findAll('.session-item')).toHaveLength(0)
    await wrapper.get('.project-overflow-trigger button').trigger('click'); await selectMenu('view-archive')
    expect(document.querySelector('[role="dialog"]')).not.toBeNull()
    const drawer = wrapper.getComponent(ArchivedSessionsDrawer)
    await drawer.getComponent(SessionItem).get('.session-primary-action button').trigger('click')
    expect(wrapper.emitted('restore-request')).toEqual([['last-session']])
    store.sessions = [session({ id: 'last-session', processState: 'stopped' })]
    await nextTick()
    expect(store.projectGroups).toHaveLength(1)
    expect(wrapper.findAllComponents(ProjectNode)).toHaveLength(1)
    await drawer.getComponent({ name: 'AppDrawer' }).vm.$emit('update:open', false)
    await wrapper.get('.project-main').trigger('click')
    expect(wrapper.findAll('.session-item')).toHaveLength(1)
  })

  // Search is temporary expansion: project match shows all rows, session match shows only matching rows, clearing restores explicit collapse.
  it('Tree_SearchAndExpandState_007', async () => {
    const normal = group([session(), session({ id: 'codex-1', cli: 'codex', title: 'Fix auth' })])
    const wrapper = panel({ projectGroups: [normal], archivedSessions: [] })
    const search = wrapper.get('.search-input')
    expect(wrapper.findAll('.session-item')).toHaveLength(0)
    await search.setValue('AUTH')
    expect(wrapper.findAll('.session-item')).toHaveLength(1)
    expect(wrapper.get('.session-name').text()).toBe('Fix auth')
    await wrapper.get('.project-main').trigger('click')
    await search.setValue('game')
    expect(wrapper.findAll('.session-item')).toHaveLength(2)
    await search.setValue('/WORK')
    expect(wrapper.findAll('.session-item')).toHaveLength(2)
    await search.setValue('')
    expect(wrapper.findAll('.session-item')).toHaveLength(0)
    await wrapper.get('.project-main').trigger('click')
    await search.setValue('auth'); await search.setValue('')
    expect(wrapper.findAll('.session-item')).toHaveLength(2)
    await search.setValue('missing')
    expect(wrapper.text()).toContain('No sessions found')
  })

  // Explicit archived-view access remains available while search filters every project out.
  it('Tree_GlobalArchivedAccessDuringSearch_008', async () => {
    const wrapper = panel({ projectGroups: [], archivedSessions: [session({ archived: true })] })
    await wrapper.get('.search-input').setValue('missing')
    await wrapper.get('[data-view-archived]').trigger('click')
    expect(wrapper.getComponent(ArchivedSessionsDrawer).props('project')).toBeNull()
    expect(wrapper.getComponent(ArchivedSessionsDrawer).findAllComponents(SessionItem)).toHaveLength(1)
    expect(wrapper.find('.options-content').exists()).toBe(false)
    expect(wrapper.find('input[type="checkbox"]').exists()).toBe(false)
    expect(wrapper.html()).not.toContain('skip-permissions')
  })

  // Long names cannot shrink arrow/marker/action columns; CSS-rule assertions are not real Windows scaling certification.
  it('Tree_LongNameFixedColumns_009', () => {
    const name = '项'.repeat(80)
    const wrapper = node(group([session({ title: 'S'.repeat(80) })], { name }))
    expect(wrapper.get('.session-name').text()).toBe('S'.repeat(80))
    const sessionCss = rules('src/components/sessions/SessionItem.vue')
    expect(sessionCss.find(rule => rule.selectorText === '.session-item')!.style.getPropertyValue('grid-template-columns')).toBe('20px minmax(0, 1fr) 38px 20px 20px')
    expect(wrapper.get('.project-name').text()).toBe(name)
    expect(wrapper.findAll('[data-project-quick-action]')).toHaveLength(1)
    const css = rules('src/components/sessions/ProjectNode.vue')
    const row = css.find(rule => rule.selectorText === '.project-row')!
    expect(row.style.getPropertyValue('display')).toBe('grid')
    expect(row.style.getPropertyValue('grid-template-columns')).toBe('20px minmax(0, 1fr) 20px 28px 28px')
    expect(row.style.getPropertyValue('height')).toBe('var(--project-row-height)')
    const title = css.find(rule => rule.selectorText === '.project-name')!
    expect(title.style.getPropertyValue('overflow')).toBe('hidden')
    expect(title.style.getPropertyValue('text-overflow')).toBe('ellipsis')
    expect(title.style.getPropertyValue('white-space')).toBe('nowrap')
    expect(css.filter(rule => /:hover|:focus-within/.test(rule.selectorText)).every(rule => !rule.style.getPropertyValue('grid-template-columns'))).toBe(true)
  })

  // Inner controls and session rename consume their keys rather than collapsing the project or closing the panel.
  it('Tree_NestedKeyboardControls_010', async () => {
    const wrapper = panel({ projectGroups: [group()], archivedSessions: [], selectedId: 'claude-1' })
    await wrapper.get('.project-main').trigger('click')
    await wrapper.get('.project-overflow-trigger button').trigger('keydown', { key: 'Enter' })
    expect(wrapper.findAll('.session-item')).toHaveLength(1)
    ;(wrapper.get('.session-item').element as HTMLElement).focus()
    await wrapper.get('.session-item').trigger('keydown', { key: 'F2' })
    await wrapper.setProps({ projectGroups: [group([session({ renameState: 'editing' })])] })
    const input = wrapper.get('.session-name-wrapper input')
    await input.setValue('New name'); await input.trigger('keydown', { key: 'Enter' })
    expect(wrapper.emitted('rename-commit')).toEqual([['claude-1', 'New name']])
    await wrapper.setProps({ projectGroups: [group()] })
    ;(wrapper.get('.session-item').element as HTMLElement).focus()
    await wrapper.get('.session-item').trigger('keydown', { key: 'F2' })
    await wrapper.setProps({ projectGroups: [group([session({ renameState: 'editing' })])] })
    await wrapper.get('.session-name-wrapper input').trigger('keydown', { key: 'Escape' })
    await wrapper.setProps({ projectGroups: [group()] })
    expect(wrapper.emitted('close')).toBeUndefined()
    expect(wrapper.findAll('.session-item')).toHaveLength(1)
    ;(wrapper.get('.project-main').element as HTMLElement).focus()
    await wrapper.get('.project-main').trigger('keydown', { key: ' ' })
    expect(wrapper.findAll('.session-item')).toHaveLength(0)
  })

  // The intermediate older container must not interpret a unified create request as its legacy PTY launch event.
  it('Tree_NewSessionIsolatedFromLegacyContainer_013', async () => {
    useUnifiedSessionsStore().sessions = [session()]
    const wrapper = mount(SidebarPanel, { attachTo: document.body,
      props: { visible: true }, global: { plugins: [i18n] } })
    mounted.push(wrapper)
    await wrapper.get('[data-project-quick-action]').trigger('click'); await nextTick(); await selectMenu('codex')
    expect(wrapper.emitted('newSession')).toBeUndefined()
    expect(wrapper.getComponent(SessionsPanel).emitted('new-session-request')).toEqual([[{ projectKey: '/work/game', projectPath: '/work/game', intent: 'codex' }]])
  })

  // Shared menu's Escape handling must precede the panel's close handler.
  it('Tree_MenuEscapeDoesNotClosePanel_011', async () => {
    const wrapper = panel({ projectGroups: [group()], archivedSessions: [] })
    await wrapper.get('.project-overflow-trigger button').trigger('click'); await nextTick()
    document.querySelector<HTMLElement>('[role="menu"]')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    await nextTick()
    expect(document.querySelector('[role="menu"]')).toBeNull()
    expect(wrapper.emitted('close')).toBeUndefined()
    const search = wrapper.get('.search-input').element as HTMLElement
    // 冻结时钟下 Vue 的 capture/bubble 事件时间戳仍须晚于监听器挂载。
    vi.setSystemTime(now + 1)
    search.focus(); search.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    expect(wrapper.emitted('close')).toEqual([[]])
  })

  it('Tree_EscapeBelongsToFocusedList_028', async () => {
    const wrapper = panel({ projectGroups: [group()], archivedSessions: [] })
    const terminal = document.createElement('textarea'); terminal.className = 'xterm-helper-textarea'; document.body.append(terminal); terminal.focus()
    const event = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })
    terminal.dispatchEvent(event)
    expect(event.defaultPrevented).toBe(false); expect(wrapper.emitted('close')).toBeUndefined()
    const search = wrapper.get('.search-input').element as HTMLElement; search.focus()
    vi.setSystemTime(now + 1)
    search.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, isComposing: true }))
    expect(wrapper.emitted('close')).toBeUndefined()
    search.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }))
    expect(wrapper.emitted('close')).toEqual([[]])
  })

  it('Tree_ComposingProjectKeysStayUnclaimed_029', async () => {
    const wrapper = node()
    const main = wrapper.get('.project-main').element as HTMLElement; main.focus()
    const event = new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true, isComposing: true })
    main.dispatchEvent(event)
    expect(event.defaultPrevented).toBe(false); expect(wrapper.emitted('toggle-expand')).toBeUndefined()
  })
})
