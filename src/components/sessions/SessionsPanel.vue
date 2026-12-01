<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useUnifiedSessionsStore } from '@/stores/unifiedSessions'
import { useProjectsStateStore } from '@/stores/projectsState'
import { matchProjectQuery, projectBasename } from '@/utils/displayName'
import { normalizePath, sameProjectPath } from '@/utils/path'
import { compareProjectGroups } from '@/utils/projectGroupOrder'
import { isTextEditingTarget, ownsListKeyboardEvent } from '@/utils/keyboardScope'
import AppInput from '@/components/ui/AppInput.vue'
import AppButton from '@/components/ui/AppButton.vue'
import IconButton from '@/components/ui/IconButton.vue'
import PanelHeader from '../sidebar/PanelHeader.vue'
import ProjectNode from './ProjectNode.vue'
import ArchivedSessionsDrawer from './ArchivedSessionsDrawer.vue'
import type {
  ProjectActionRequest, SessionMenuAction, SessionPrimaryAction, SessionTreeConfirmationRequest,
  UnifiedCliKind, UnifiedProjectGroup, UnifiedProjectIdentity, UnifiedSession, NewSessionRequest,
} from '@/types/unifiedSession'

// Adapter setup, initial reads and runtime dispatch belong to the workspace container.
// Props permit that container to provide an already-loaded unified projection.
defineOptions({ inheritAttrs: false })
const props = withDefaults(defineProps<{
  active?: boolean
  projectGroups?: UnifiedProjectGroup[]
  archivedSessions?: UnifiedSession[]
  selectedId?: string | null
  currentProjectPath?: string | null
  loading?: boolean
}>(), { active: true })
const emit = defineEmits<{
  close: []
  'add-project': []
  'select-project': [project: UnifiedProjectIdentity]
  refresh: []
  'toggle-expand': [projectKey: string]
  'new-session-request': [project: NewSessionRequest]
  'project-action': [request: ProjectActionRequest]
  activate: [id: string]
  'primary-action': [id: string, action: SessionPrimaryAction]
  'menu-action': [id: string, action: SessionMenuAction]
  'rename-commit': [id: string, title: string]
  'rename-cancel': [id: string]
  'confirmation-request': [request: SessionTreeConfirmationRequest]
  'restore-request': [id: string]
}>()
const { t } = useI18n()
const store = useUnifiedSessionsStore()
const projects = useProjectsStateStore()
const searchQuery = ref('')
const activeSessionsOnly = ref(false)
const panel = ref<HTMLElement | null>(null)
const searchInput = ref<InstanceType<typeof AppInput> | null>(null)
const quickSwitch = ref(false)
function searchField(): HTMLInputElement | null {
  return searchInput.value?.$el.querySelector('input') ?? null
}
function clearSearch() {
  searchQuery.value = ''
  if (props.active) searchField()?.focus()
}
async function focusSearch() {
  quickSwitch.value = true
  await nextTick()
  if (props.active) {
    const input = searchField()
    input?.focus(); input?.select()
  }
}
defineExpose({ focusSearch })
const expandedKeys = ref(new Set<string>())
// 与 expandedKeys 同层同语义：纯内存态，空集即全展开。键为 `${projectKey}::${cli}`。
const collapsedCliGroups = ref(new Set<string>())
const archivedOpen = ref(false)
const archivedProject = ref<UnifiedProjectIdentity | null>(null)
// A persistent tree is not an active surface after navigation/collapse. Its
// teleported modal must release focus, without resetting search or expansion.
watch(() => props.active, active => {
  if (!active) {
    quickSwitch.value = false
    archivedOpen.value = false
    archivedProject.value = null
  }
}, { flush: 'sync' })
const normalGroups = computed(() => props.projectGroups ?? store.projectGroups)
const archived = computed(() => (props.archivedSessions ?? store.sessions).filter(session => session.archived)
  .map(session => store.isResumePending(session) ? { ...session, resumePending: true } : session))
// 创建序键一次性冻结：优先 CLI 创建时间，缺失时以 tab 创建时间或首见活动时间近似。
// 历史读取失败时 adapter 可能暂时回退 tab 创建时间，同一行仍须保留最初的位置。
// 行位置不随后续活动、打开状态或刷新变化。
const createdKeys = ref(new Map<string, number>())
watch(() => normalGroups.value, groups => {
  // 延迟复制：常态刷新没有新兜底行时零分配。
  let next: Map<string, number> | null = null
  for (const group of groups) {
    for (const row of group.sessions) {
      if (row.archived || createdKeys.value.has(row.id)) continue
      next ??= new Map(createdKeys.value)
      const fallback = row.opened === true && row.lastOpenedAt ? row.lastOpenedAt
        : Number.isFinite(row.lastActivityAt) ? row.lastActivityAt : 0
      next.set(row.id, row.createdAt ?? fallback)
    }
  }
  // 键只增不删：来源读取失败会临时清空该来源的行，删除键会让同一行在恢复后按新活动
  // 时间重新插入而跳动。键的数量与出现过的会话身份同阶，不构成无界增长。
  if (next) createdKeys.value = next
}, { immediate: true })
function createdOrder(a: UnifiedSession, b: UnifiedSession): number {
  return (createdKeys.value.get(b.id) ?? 0) - (createdKeys.value.get(a.id) ?? 0) || a.id.localeCompare(b.id)
}
const selectedId = computed(() => props.selectedId === undefined ? store.activeSessionId : props.selectedId)
const loading = computed(() => props.loading ?? store.loading)
const stateReady = computed(() => props.projectGroups !== undefined || projects.loaded)
const stateError = computed(() => props.projectGroups === undefined && projects.error)
const searching = computed(() => !!searchQuery.value.trim())
function refreshSessions() {
  if (!props.active) return
  emit('refresh')
}
// 上游组对象在无关变化时已保持身份；这里按输入组对象缓存输出，
// 归档过滤与排序结果不变时复用同一输出对象，避免所有 ProjectNode 重渲染。
const allGroupsCache = new WeakMap<UnifiedProjectGroup, { output: UnifiedProjectGroup; sessions: UnifiedSession[] }>()
const allGroups = computed<UnifiedProjectGroup[]>(() => {
  const groups = normalGroups.value.filter(group => !group.hidden).map(group => {
    const sessions = group.sessions.filter(session => !session.archived).sort(createdOrder)
    const cached = allGroupsCache.get(group)
    if (cached && cached.sessions.length === sessions.length
      && sessions.every((row, index) => row === cached.sessions[index])) return cached.output
    const output = { ...group, sessions }
    allGroupsCache.set(group, { output, sessions })
    return output
  })
  const seen = new Set(normalGroups.value.map(group => normalizePath(group.projectPath)))
  const pinned = new Set(projects.pinnedProjects.map(normalizePath))
  // Task 5 intentionally omits all-archived projects. Keep one empty project shell
  // for their archive menu, plus a global drawer entry that survives search.
  for (const session of archived.value) {
    const key = normalizePath(session.projectPath)
    if (seen.has(key)) continue
    seen.add(key)
    groups.push({ projectKey: key, projectPath: session.projectPath,
      name: projects.displayNames.get(key) ?? projectBasename(session.projectPath),
      sessions: [], pinned: pinned.has(key), hidden: false, runningCount: 0,
      needsUserCount: 0, lastActivityAt: session.lastActivityAt })
  }
  return groups.sort(compareProjectGroups)
})
const activeGroupsCache = new WeakMap<UnifiedProjectGroup, UnifiedProjectGroup>()
const displayedGroups = computed(() => {
  const query = searchQuery.value.trim().toLowerCase()
  // opened 由 adapter 的实际 tab 生命周期投影；空闲或已结束但未关闭仍属于打开会话。
  const groups = activeSessionsOnly.value ? allGroups.value.flatMap(group => {
    const sessions = group.sessions.filter(session => session.opened === true)
    if (!sessions.length) return []
    const cached = activeGroupsCache.get(group)
    if (cached && cached.sessions.length === sessions.length
      && sessions.every((row, index) => row === cached.sessions[index])) return [cached]
    const output = { ...group, sessions }
    activeGroupsCache.set(group, output)
    return [output]
  }) : allGroups.value
  if (!query) return groups
  return groups.flatMap(group => {
    if (matchProjectQuery(group.name, projectBasename(group.projectPath), group.projectPath, query)) return [group]
    const sessions = group.sessions.filter(session => session.title.toLowerCase().includes(query) || session.renameState === 'editing' || session.renameState === 'saving')
    return sessions.length ? [{ ...group, sessions }] : []
  })
})
function newSessionRequest(request: NewSessionRequest) {
  if (request.intent === 'claude' || request.intent === 'codex' || request.intent === 'opencode' || request.intent === 'antigravity') {
    expandedKeys.value = new Set([...expandedKeys.value, request.projectKey])
    // 目标 CLI 组折叠时新建行不可见，取消/重试入口也随之隐藏，必须一并展开。
    collapsedCliGroups.value = new Set([...collapsedCliGroups.value].filter(key => key !== `${request.projectKey}::${request.intent}`))
  }
  emit('new-session-request', request)
}
function toggleExpand(key: string) {
  if (searching.value) return
  const next = new Set(expandedKeys.value)
  if (next.has(key)) next.delete(key)
  else next.add(key)
  expandedKeys.value = next
  emit('toggle-expand', key)
}
function toggleCliGroup(projectKey: string, cli: UnifiedCliKind) {
  const key = `${projectKey}::${cli}`
  const next = new Set(collapsedCliGroups.value)
  if (next.has(key)) next.delete(key)
  else next.add(key)
  collapsedCliGroups.value = next
}
function showArchived(project: UnifiedProjectIdentity | null = null) {
  if (!props.active) return
  archivedProject.value = project
  archivedOpen.value = true
}
function projectAction(request: ProjectActionRequest) {
  if (request.action === 'view-archive') showArchived({ projectKey: request.projectKey, projectPath: request.projectPath })
  emit('project-action', request)
}
function onTreeKeydown(event: KeyboardEvent) {
  if (!props.active || !ownsListKeyboardEvent(event, panel.value) || event.ctrlKey || event.metaKey || event.altKey || event.shiftKey
    || archivedOpen.value) return
  const target = event.target instanceof HTMLElement ? event.target : null
  if (!target || target.closest('[role="menu"]')) return
  const search = target.matches('.search-input')
  if (!search && (isTextEditingTarget(target) || target.closest('button'))) return
  const rows = [...(panel.value?.querySelectorAll<HTMLElement>('.panel-content .project-row, .panel-content [data-session-row]') ?? [])]
    .filter(element => {
      // 折叠组保留常驻行；方向键只能落在可见列表中的行。
      const list = element.closest<HTMLElement>('.session-list')
      return !list || getComputedStyle(list).display !== 'none'
    })
  const row = target.closest<HTMLElement>('.project-row, [data-session-row]')
  if (event.key === 'Enter' && quickSwitch.value && row?.classList.contains('project-row')) {
    const group = displayedGroups.value.find(group => group.projectKey === row.dataset.projectKey)
    if (group) { event.preventDefault(); event.stopPropagation(); quickSwitch.value = false; emit('select-project', group) }
    return
  }
  if (!['ArrowDown', 'ArrowUp'].includes(event.key) || (!search && !row)) return
  const index = row ? rows.indexOf(row) : -1
  const next = index < 0 ? (event.key === 'ArrowDown' ? 0 : rows.length - 1)
    : Math.max(0, Math.min(rows.length - 1, index + (event.key === 'ArrowDown' ? 1 : -1)))
  if (rows[next]) { event.preventDefault(); event.stopPropagation(); rows[next].focus(); rows[next].scrollIntoView?.({ block: 'nearest' }) }
}
function onKeydown(event: KeyboardEvent) {
  if (!props.active || !ownsListKeyboardEvent(event, panel.value) || archivedOpen.value || event.repeat
    || event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return
  const target = event.target instanceof Element ? event.target : null
  if (target?.closest('[role="menu"]') || isTextEditingTarget(target) && !target?.matches('.search-input')) return
  if (event.key === 'Escape') { event.preventDefault(); event.stopPropagation(); quickSwitch.value = false; emit('close') }
}
</script>

<template>
  <div ref="panel" class="sessions-panel" @keydown.capture="onTreeKeydown" @keydown="onKeydown">
    <PanelHeader :title="t('sessions')" @close="emit('close')">
      <template #title-trailing><slot name="title-trailing" /></template>
      <template #actions>
        <IconButton :label="t('addProject')" @click="emit('add-project')">
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M12 5v14M5 12h14" /></svg>
        </IconButton>
        <IconButton data-view-archived :label="t('archivedSessions')" @click="showArchived()">
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M4 8h16v12H4zM3 4h18v4H3zm6 8h6" /></svg>
        </IconButton>
        <IconButton :label="t('refreshSessions')" :disabled="loading" :loading="loading" @click="refreshSessions">
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M20 7v5h-5m5 0a8 8 0 1 0-2 6" /></svg>
        </IconButton>
      </template>
    </PanelHeader>
    <div class="search-box">
      <AppInput ref="searchInput" v-model="searchQuery" class="search-input" size="compact" :aria-label="t('searchSessions')" :placeholder="t('searchSessions')" />
      <IconButton v-if="searchQuery" :label="t('clearSearch')" @click="clearSearch">
        <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="m6 6 12 12M18 6 6 18" /></svg>
      </IconButton>
    </div>
    <div class="session-filters">
      <AppButton data-active-session-filter variant="ghost" size="compact" :aria-pressed="activeSessionsOnly"
        :disabled="!active" @click="activeSessionsOnly = !activeSessionsOnly">{{ t('activeSessionsOnly') }}</AppButton>
    </div>
    <div class="panel-content" role="tree" :aria-label="t('sessions')">
      <div v-if="stateError" class="state-hint">
        <span>{{ t('projectsLoadFailed') }}</span>
        <AppButton size="compact" @click="refreshSessions">{{ t('retry') }}</AppButton>
      </div>
      <div v-else-if="!stateReady" class="loading-indicator">{{ t('loading') }}</div>
      <template v-else>
        <ProjectNode v-for="group in displayedGroups" :key="group.projectKey" :project="group" :surface-active="active"
          :expanded="searching || expandedKeys.has(group.projectKey) || group.sessions.some(row => row.renameState === 'editing' || row.renameState === 'saving')" :disable-toggle="searching"
          :collapsed-cli-groups="collapsedCliGroups" @toggle-cli-group="toggleCliGroup"
          :is-current="sameProjectPath(group.projectPath, currentProjectPath ?? '')" :selected-id="selectedId"
          @toggle-expand="toggleExpand" @new-session-request="newSessionRequest" @project-action="projectAction"
          @activate="emit('activate', $event)" @primary-action="(id, action) => emit('primary-action', id, action)"
          @menu-action="(id, action) => emit('menu-action', id, action)"
          @rename-commit="(id, title) => emit('rename-commit', id, title)" @rename-cancel="emit('rename-cancel', $event)"
          @confirmation-request="emit('confirmation-request', $event)" />
        <div v-if="displayedGroups.length === 0 && !loading" class="empty-hint" role="status">{{ t(searching ? 'noSessionsFound' : activeSessionsOnly ? 'noActiveSessions' : 'noProjectsYet') }}</div>
        <div v-if="loading && displayedGroups.length === 0" class="loading-indicator">{{ t('loading') }}</div>
      </template>
    </div>
    <ArchivedSessionsDrawer v-model:open="archivedOpen" :sessions="archived" :project="archivedProject"
      @restore-request="emit('restore-request', $event)" @menu-action="(id, action) => emit('menu-action', id, action)"
      @rename-commit="(id, title) => emit('rename-commit', id, title)" @rename-cancel="emit('rename-cancel', $event)" />
  </div>
</template>

<style scoped>
.sessions-panel { display: flex; flex-direction: column; height: 100%; min-width: 0; }
.search-box { display: flex; align-items: center; gap: 4px; padding: 8px 12px; }
.search-box :deep(.ui-field) { flex: 1; min-width: 0; }
.search-box :deep(.search-input) { width: 100%; }
.session-filters { display: flex; padding: 0 12px 8px; }
.session-filters [aria-pressed="true"] { color: var(--text-primary); border-color: var(--selected-border); background: var(--selected-bg); }
.panel-content { flex: 1; overflow-y: auto; padding: 0 8px; min-height: 0; min-width: 0; }
.empty-hint, .loading-indicator { text-align: center; padding: 12px 8px; font-size: 12px; color: var(--text-secondary); }
.state-hint { display: flex; flex-direction: column; align-items: center; gap: 8px; padding: 12px; color: var(--text-secondary); }
</style>
