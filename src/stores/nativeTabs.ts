import { defineStore } from 'pinia'
import { reactive, ref } from 'vue'
import type { LaunchStatus } from '@/api/cliLaunchAttempt'
import type { LaunchAction, NativeCliKind } from '@/types/cli'
import { parseU64 } from '@/utils/nativeIdentity'
import type { ObservationState } from '@/integrations/registry'
import type { ObserverInstallation, ObserverReasonCode } from '@/api/observer'
import { createNativeId } from '@/utils/nativeId'
import { logMessage } from '@/api/tauri'
import type { NativeObservationNotice, NativeObservationNoticeState } from '@/types/nativeObservationNotice'
import { nativeNoticeReasonCode } from '@/types/nativeObservationNotice'
import { useHookStore } from './hook'
import type { CodexProgramStatus } from '@/terminal/codexProgramStatus'

export type NativeTabStatus =
  | 'stopped'
  | 'starting'
  | 'running'
  | 'unknown'
  | 'failed'
  | 'exited'

export interface NativeCliTab {
  /** Read-only history identity retained by an explicitly resumed catalog item. */
  sourceSessionKey?: string
  /** 认证 hook 观察回填的运行中 CLI 会话身份；仅用于显示认领，不是授权证据。 */
  observedSessionId?: string
  tabId: string
  cli: NativeCliKind
  projectId: string
  projectPath: string
  profileId: string
  profileRevision: string
  requestId: string
  runId: string
  generation: number
  action: LaunchAction
  status: NativeTabStatus
  errorCode: string | null
  launchRevision: string | null
  title: string
  /** 当前解析器的标题失效序号，仅触发已证明来源的只读补读。 */
  titleChangeRevision?: number
  /** 认证身份事件触发同源历史补读；标题序号额外覆盖异步自动命名。 */
  historyChangeRevision?: number
  historyTitleRevision?: number
  createdAt: number
  lastActivityAt: number
  attentionState?: 'none' | 'needs-user'
  activityState?: ObservationState['activity']
  observationState?: ObservationState['observation']
  observerReasonCode?: ObserverReasonCode
  observationNotice?: NativeObservationNoticeState
  /** 当前 owned TUI 的 OSC 7501 提示，不与认证 hook 或历史回合事实混用。 */
  codexProgramStatus?: CodexProgramStatus
}

export interface NativeAttemptIdentity {
  requestId: string
  runId: string
  generation: number
}

export interface NativeTabCreate {
  preparedIdentity?: { tabId: string; requestId: string; runId: string }
  sourceSessionKey?: string
  cli: NativeCliKind
  projectId: string
  projectPath: string
  profileId: string
  profileRevision: string
  action: LaunchAction
  title?: string
}

export function captureNativeAttempt(
  tab: Pick<NativeCliTab, 'requestId' | 'runId' | 'generation'>,
): NativeAttemptIdentity {
  return {
    requestId: tab.requestId,
    runId: tab.runId,
    generation: tab.generation,
  }
}

export function matchesNativeAttempt(
  tab: Pick<NativeCliTab, 'requestId' | 'runId' | 'generation'> | undefined,
  attempt: NativeAttemptIdentity,
): boolean {
  return Boolean(
    tab
    && tab.requestId === attempt.requestId
    && tab.runId === attempt.runId
    && tab.generation === attempt.generation,
  )
}

function id(prefix: string): string {
  return createNativeId(prefix)
}

function text(value: string, code: string): string {
  if (!value || value.includes('\0')) throw new Error(code)
  return value
}

function revision(value: string): string {
  try {
    parseU64(value)
    return value
  } catch {
    throw new Error('INVALID_PROFILE_REVISION')
  }
}

function copyAction(action: LaunchAction): LaunchAction {
  switch (action.kind) {
    case 'new':
    case 'continue-recent':
      return { kind: action.kind }
    case 'resume-picker':
      return { kind: 'resume-picker', scope: action.scope }
    case 'resume-id':
      return { kind: 'resume-id', nativeSessionId: action.nativeSessionId }
    case 'raw':
      return { kind: 'raw', argv: [...action.argv] }
  }
}

const noticeKinds = new Set<NativeObservationNotice['kind']>([
  'prompt-submitted', 'tool-started', 'tool-ended', 'tool-failed', 'reply-ended', 'reply-failed',
  'permission-requested', 'input-requested', 'subagent-started', 'subagent-ended', 'compaction-started', 'compaction-ended',
])
function emptyNotices(): NativeObservationNoticeState { return { recent: null, unreadReplyEnd: null, lastPromptSubmitted: null } }
function copyNotice(notice: NativeObservationNotice): NativeObservationNotice {
  return { kind: notice.kind, eventId: notice.eventId, receivedAt: notice.receivedAt, runId: notice.runId, generation: notice.generation, ...(notice.reasonCode ? { reasonCode: notice.reasonCode } : {}) }
}
function copyNotices(state: NativeObservationNoticeState): NativeObservationNoticeState {
  return { recent: state.recent && copyNotice(state.recent), unreadReplyEnd: state.unreadReplyEnd && copyNotice(state.unreadReplyEnd), lastPromptSubmitted: state.lastPromptSubmitted && copyNotice(state.lastPromptSubmitted) }
}
function validNotice(notice: NativeObservationNotice, attempt: NativeAttemptIdentity): boolean {
  return Boolean(notice && noticeKinds.has(notice.kind) && typeof notice.eventId === 'string'
    && notice.eventId.length <= 128 && /^[A-Za-z0-9._:-]+$/.test(notice.eventId)
    && Number.isSafeInteger(notice.receivedAt) && notice.receivedAt >= 0
    && notice.runId === attempt.runId && notice.generation === attempt.generation
    && (notice.reasonCode === undefined || nativeNoticeReasonCode(notice.kind, notice.reasonCode) === notice.reasonCode))
}

function snapshot(tab: NativeCliTab): NativeCliTab {
  return {
    ...tab,
    action: copyAction(tab.action),
    ...(tab.observationNotice ? { observationNotice: copyNotices(tab.observationNotice) } : {}),
  }
}

function statusFromLaunch(value: LaunchStatus): {
  status: NativeTabStatus
  errorCode: string | null
} {
  switch (value.phase) {
    case 'reserved':
    case 'starting':
      return { status: 'starting', errorCode: null }
    case 'running':
      return { status: 'running', errorCode: null }
    case 'indeterminate':
      return { status: 'unknown', errorCode: 'LAUNCH_STATE_UNKNOWN' }
    case 'failed':
      return { status: 'failed', errorCode: value.failure ?? 'LAUNCH_FAILED' }
    case 'cancelled':
      return { status: 'failed', errorCode: value.failure ?? 'LAUNCH_CANCELLED' }
    case 'exited':
      return { status: 'exited', errorCode: null }
  }
}

export const useNativeTabsStore = defineStore('native-cli-tabs', () => {
  const tabs = reactive(new Map<string, NativeCliTab>())
  const activeTabId = ref<string | null>(null)
  // Positive resource-scope proof only: false/absent receipts are not evidence
  // that launch was never submitted. Bind proof to the exact local attempt.
  const unstartedAttempts = reactive(new Map<string, NativeAttemptIdentity>())
  const frozenLaunchReceipts = new Map<string, string>()
  // At most one safe latest projection per starting tab, bound to the exact attempt.
  const pendingAttention = new Map<string, { attempt: NativeAttemptIdentity; state: ObservationState }>()
  const pendingNotices = new Map<string, { attempt: NativeAttemptIdentity; state: NativeObservationNoticeState }>()
  // Never evict IDs within an attempt: at the cap, fail closed rather than allow replay.
  const noticeLedgers = new Map<string, { attempt: NativeAttemptIdentity; seen: Map<string, NativeObservationNotice> }>()
  function clearNoticeProjection(tabId: string): void {
    pendingNotices.delete(tabId)
    const value = tabs.get(tabId)
    if (value) value.observationNotice = emptyNotices()
  }
  /** Receipt proof binds the private request identity omitted from the safe DTO. */
  function hasOwnedObservationNotice(tabId: string, attempt: NativeAttemptIdentity): boolean {
    const value = tabs.get(tabId), ledger = noticeLedgers.get(tabId)
    if (!value || !['running', 'exited', 'stopped'].includes(value.status) || value.cli !== 'claude' || value.action.kind === 'raw'
      || !matchesNativeAttempt(value, attempt) || !ledger || !matchesNativeAttempt(value, ledger.attempt)) return false
    const notices = [value.observationNotice?.recent, value.observationNotice?.unreadReplyEnd, value.observationNotice?.lastPromptSubmitted].filter(Boolean) as NativeObservationNotice[]
    return notices.length > 0 && notices.every(notice => {
      const accepted = ledger.seen.get(notice.eventId)
      return validNotice(notice, attempt) && !!accepted && accepted.kind === notice.kind && accepted.receivedAt === notice.receivedAt && accepted.reasonCode === notice.reasonCode
    }) && (!value.observationNotice?.unreadReplyEnd || value.observationNotice.unreadReplyEnd.kind === 'reply-ended')
      && (!value.observationNotice?.lastPromptSubmitted || value.observationNotice.lastPromptSubmitted.kind === 'prompt-submitted')
  }
  function applyObservationNotice(tabId: string, attempt: NativeAttemptIdentity, notice: NativeObservationNotice): boolean {
    const value = tabs.get(tabId)
    if (!value || !matchesNativeAttempt(value, attempt) || value.cli !== 'claude' || value.action.kind === 'raw'
      || !['starting', 'running'].includes(value.status) || !validNotice(notice, attempt)) return false
    let ledger = noticeLedgers.get(tabId)
    if (ledger && !matchesNativeAttempt(value, ledger.attempt)) { clearNoticeProjection(tabId); return false }
    if (!ledger) {
      ledger = { attempt: captureNativeAttempt(value), seen: new Map() }
      noticeLedgers.set(tabId, ledger)
    }
    if (ledger.seen.has(notice.eventId) || ledger.seen.size >= 1024) return false
    ledger.seen.set(notice.eventId, copyNotice(notice))
    const pending = pendingNotices.get(tabId)
    const previous = value.status === 'starting' ? pending && matchesNativeAttempt(value, pending.attempt) ? pending.state : emptyNotices()
      : value.observationNotice ?? emptyNotices()
    const state = { recent: copyNotice(notice), unreadReplyEnd: notice.kind === 'reply-ended' ? copyNotice(notice)
      : previous.unreadReplyEnd && copyNotice(previous.unreadReplyEnd), lastPromptSubmitted: notice.kind === 'prompt-submitted' ? copyNotice(notice) : previous.lastPromptSubmitted && copyNotice(previous.lastPromptSubmitted) }
    if (value.status === 'starting') pendingNotices.set(tabId, { attempt: captureNativeAttempt(value), state })
    else { value.observationNotice = state; value.lastActivityAt = Date.now() }
    return true
  }
  function ackReplyEndNotice(tabId: string, attempt: NativeAttemptIdentity, eventId: string): boolean {
    const value = tabs.get(tabId)
    if (!value || !hasOwnedObservationNotice(tabId, attempt)) return false
    const state = value.observationNotice, unread = state?.unreadReplyEnd
    if (!unread || unread.kind !== 'reply-ended' || unread.eventId !== eventId || !validNotice(unread, attempt)) return false
    value.observationNotice = { ...copyNotices(state), unreadReplyEnd: null }
    return true
  }
  const frozenIdentity = (tab: NativeCliTab) => JSON.stringify([tab.requestId, tab.runId, tab.generation,
    tab.cli, tab.profileId, tab.profileRevision, tab.projectId, tab.projectPath, tab.sourceSessionKey, tab.action])
  /** Positive receipt proof only; a locally assigned status is not admission evidence. */
  function hasFrozenLaunchReceipt(tabId: string): boolean {
    const tab = tabs.get(tabId)
    return !!tab && tab.status !== 'starting' && tab.launchRevision !== null
      && frozenLaunchReceipts.get(tabId) === frozenIdentity(tab)
  }
  function hasUnstartedAttempt(tabId: string): boolean {
    const proof = unstartedAttempts.get(tabId)
    return !!proof && matchesNativeAttempt(tabs.get(tabId), proof)
  }

  function create(input: NativeTabCreate): NativeCliTab {
    if (input.cli !== 'claude' && input.cli !== 'codex' && input.cli !== 'opencode' && input.cli !== 'antigravity') {
      throw new Error('NATIVE_CLI_REQUIRED')
    }
    const tabId = input.preparedIdentity?.tabId ?? id('tab')
    if (tabs.has(tabId)) throw new Error('TAB_ID_CONFLICT')
    if (input.preparedIdentity && Object.values(input.preparedIdentity).some(value => !value || value.includes('\0'))) {
      throw new Error('INVALID_REQUEST')
    }
    const value: NativeCliTab = {
      tabId,
      ...(input.sourceSessionKey ? { sourceSessionKey: input.sourceSessionKey } : {}),
      cli: input.cli,
      projectId: text(input.projectId, 'PROJECT_ID_REQUIRED'),
      projectPath: text(input.projectPath, 'PROJECT_PATH_REQUIRED'),
      profileId: text(input.profileId, 'PROFILE_ID_REQUIRED'),
      profileRevision: revision(input.profileRevision),
      requestId: input.preparedIdentity?.requestId ?? id('request'),
      runId: input.preparedIdentity?.runId ?? id('run'),
      generation: 1,
      action: copyAction(input.action),
      status: 'stopped',
      errorCode: null,
      launchRevision: null,
      title: input.title?.trim() || (input.cli === 'claude' ? 'Claude Code' : input.cli === 'codex' ? 'Codex CLI' : input.cli === 'antigravity' ? 'Antigravity CLI' : 'opencode'),
      createdAt: Date.now(),
      lastActivityAt: Date.now(),
      attentionState: 'none',
      activityState: 'unknown',
      observationState: 'off',
    }
    tabs.set(tabId, value)
    unstartedAttempts.set(tabId, captureNativeAttempt(value))
    activeTabId.value = tabId
    return snapshot(value)
  }

  function tab(tabId: string): NativeCliTab | undefined {
    return tabs.get(tabId)
  }

  function byProject(projectPath: string): NativeCliTab[] {
    return [...tabs.values()].filter(item => item.projectPath === projectPath)
  }

  function setActive(tabId: string | null): void {
    if (tabId !== null && !tabs.has(tabId)) throw new Error('TAB_NOT_FOUND')
    activeTabId.value = tabId
  }

  /** Leading-edge coalescing bounds output/input catalog publication to once per
   * second per exact attempt. No timer can make an idle session look active. */
  function touch(tabId: string, attempt: NativeAttemptIdentity, at = Date.now()): void {
    const value = tabs.get(tabId)
    if (!matchesNativeAttempt(value, attempt) || !value || !Number.isFinite(at)) return
    if (at - value.lastActivityAt >= 1000) value.lastActivityAt = at
  }

  /** 认证观察回填运行中会话的 CLI 身份；同 run 幂等覆盖，随 attempt 精确校验。 */
  const identityDiagnostics = new WeakMap<NativeCliTab, { count: number; last: string }>()
  let identityDiagnosticCount = 0
  function applyObservationIdentity(tabId: string, attempt: NativeAttemptIdentity, sessionId: string, eventType = 'sessionStart'): boolean {
    const value = tabs.get(tabId)
    const eligible = value?.cli === 'codex' && matchesNativeAttempt(value, attempt)
      && value.action.kind !== 'raw' && ['starting', 'running'].includes(value.status)
      && ['sessionStart', 'userPromptSubmit', 'stop', 'sessionEnd'].includes(eventType)
      && /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i.test(sessionId.trim())
    const printableId = (id: unknown): string | null => typeof id === 'string'
      && /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i.test(id) ? id : null
    const before = printableId(value?.observedSessionId)
    const accepted = adoptObservationIdentity(tabId, attempt, sessionId, eventType)
    if (eligible && value) {
      // A local store decision is not proof of backend authentication/delivery.
      const after = printableId(value.observedSessionId)
      const ledger = identityDiagnostics.get(value) ?? { count: 0, last: '' }
      const fields = {
        run: /^run-[0-9a-f]{32}$/.test(value.runId) ? value.runId : 'redacted', generation: value.generation,
        event: eventType, outcome: accepted ? 'adopted' : 'rejected',
        reason: accepted ? before === after ? 'same-id' : before ? 'changed-id' : 'first-id'
          : before ? 'identity-mismatch' : 'initial-event', before, after }
      const record = JSON.stringify({ layer: 'frontend-identity', ...fields })
      if (identityDiagnosticCount < 128 && ledger.count < 16 && ledger.last !== record) {
        ledger.count++; identityDiagnosticCount++; ledger.last = record
        identityDiagnostics.set(value, ledger)
        try { void logMessage('info', JSON.stringify({ schema: 'codex-identity-v1', ...fields })).catch(() => {}) }
        catch { /* Logging cannot change adoption, even if the bridge is absent. */ }
        try { console.info('CC_DESK_CODEX_IDENTITY', record) } catch { /* Diagnostics cannot change adoption. */ }
      }
    }
    return accepted
  }
  /** 历史刷新 cue 的唯一落点：change 恒推进；advanceTitle 时标题读取跟随同值，
   * 保证消费端 historyCue 指纹的 change/title 配对语义不漂移。 */
  function bumpHistoryRefresh(value: NativeCliTab, advanceTitle: boolean): void {
    value.historyChangeRevision = (value.historyChangeRevision ?? 0) + 1
    if (advanceTitle) value.historyTitleRevision = value.historyChangeRevision
  }
  function adoptObservationIdentity(tabId: string, attempt: NativeAttemptIdentity, sessionId: string, eventType: string): boolean {
    const value = tabs.get(tabId)
    const identity = sessionId.trim()
    if (!identity || identity.includes('\0')) return false
    if (!value || !matchesNativeAttempt(value, attempt) || value.action.kind === 'raw' || !['starting', 'running'].includes(value.status)) return false
    if (value.cli === 'claude') {
      // 结束/工具回执可能来自切换前的会话，不能仅凭同 run 认证回写新身份。
      if (!value.observedSessionId && eventType !== 'sessionStart' && eventType !== 'userPromptSubmit') return false
      if (value.observedSessionId && value.observedSessionId !== identity && eventType !== 'sessionStart') return false
    }
    if (value.cli === 'codex') {
      if (!/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(identity)) return false
      if (!value.observedSessionId && eventType !== 'sessionStart' && eventType !== 'userPromptSubmit') return false
      const mismatch = value.observedSessionId !== undefined && value.observedSessionId !== identity && eventType !== 'sessionStart'
      // 回合结束信号（stop/userPromptSubmit）即使回报了旧 ID 也推进刷新——cue
      // 语义；sessionStart 的换采走下方采纳路径。bump 收敛到共享 helper。
      const titleCue = !mismatch || eventType === 'stop' || eventType === 'userPromptSubmit'
      bumpHistoryRefresh(value, titleCue)
      if (mismatch) return false
    }
    if (value.cli === 'opencode') {
      if (!/^ses_[A-Za-z0-9_]+$/.test(identity) || identity.length>256) return false
      // resume-id 的身份必须与冻结 locator 精确一致——任何其他 ID 连 sessionStart
      // 都拒绝（身份绑定语义）；v2 下 plugin 不加载，prepared resume 的 tab 不会
      // 先收到 sessionStart：与 locator 精确一致的 Notification 是合法首事件
      // （身份来自 prepare 的 ID 本身，通知只是刷新 cue），放行到 bump；错 ID
      // 仍拒绝。running 门保持 v1 契约：starting 阶段的通知不建立身份。
      if (value.action.kind === 'resume-id' && identity !== value.action.nativeSessionId) return false
      const locatorMatch = value.action.kind === 'resume-id'
        && identity === value.action.nativeSessionId
        && value.status === 'running'
      if (value.observedSessionId !== identity && eventType !== 'sessionStart' && !locatorMatch) return false
      // v2 观察者以 db 变化 Notification 作为刷新 cue（envelope 已由 observer
      // registry 认证；wire 序列化为 camelCase 的 "notification"）。它与
      // sessionStart 一样推进刷新 revision；Notification 不是身份来源，
      // 只推进历史重读。locatorMatch 放行的首 cue 到此为止——不写入
      // observedSessionId（身份只来自 sessionStart；claim 由冻结 locator 承担）。
      bumpHistoryRefresh(value, eventType === 'sessionStart' || eventType === 'notification')
      if (eventType === 'notification' && locatorMatch) return true
    }
    if (value.observedSessionId !== identity) {
      value.observedSessionId = identity
      value.lastActivityAt = Date.now()
    }
    return true
  }

  function applyCodexProgramStatus(tabId: string, attempt: NativeAttemptIdentity, status: CodexProgramStatus): void {
    const value = tabs.get(tabId)
    if (!value || !matchesNativeAttempt(value, attempt) || value.cli !== 'codex' || value.action.kind === 'raw'
      || !['starting', 'running'].includes(value.status) || !['idle', 'working', 'blocked', 'unknown'].includes(status)) return
    if (value.codexProgramStatus === status) return
    value.codexProgramStatus = status
    // The terminal's idle cue may precede the asynchronous title write, even
    // when no Stop hook arrives. Reuse the bounded exact-attempt history reads;
    // status is a refresh cue, never a title or session identity source.
    if (status === 'idle' && value.observedSessionId) bumpHistoryRefresh(value, true)
    value.lastActivityAt = Date.now()
  }

  function applyObservation(tabId: string, attempt: NativeAttemptIdentity, state: ObservationState): void {
    const value = tabs.get(tabId)
    if (!value || !matchesNativeAttempt(value, attempt)) return
    if (state.observation === 'off') {
      if (value.observationNotice) value.observationNotice.lastPromptSubmitted = null
      const pending = pendingNotices.get(tabId)
      if (pending && matchesNativeAttempt(value, pending.attempt)) pending.state.lastPromptSubmitted = null
    }
    const projected: ObservationState = { observation: state.observation,
      activity: value.cli !== 'codex' && state.observation === 'active' ? state.activity : 'unknown' }
    if (value.status === 'starting') {
      pendingAttention.set(tabId, { attempt: captureNativeAttempt(value), state: projected })
      return
    }
    pendingAttention.delete(tabId)
    if (value.status !== 'running') return
    const attention = ['waiting','waiting_permission','waiting_input'].includes(projected.activity) ? 'needs-user' : 'none'
    if ((value.attentionState ?? 'none') !== attention || value.activityState !== projected.activity
      || value.observationState !== projected.observation) {
      value.attentionState = attention
      value.activityState = projected.activity
      value.observationState = projected.observation
      value.observerReasonCode = projected.observation === 'active' ? undefined
        : projected.observation === 'connecting' ? 'OBSERVER_CONNECTING' : value.observerReasonCode && value.observerReasonCode !== 'OBSERVER_CONNECTING' ? value.observerReasonCode : 'OBSERVER_UNAVAILABLE'
      value.lastActivityAt = Date.now()
    }
  }

  function applyObserverInstallation(tabId: string, attempt: NativeAttemptIdentity, result: ObserverInstallation): void {
    const value = tabs.get(tabId)
    if (!value || !matchesNativeAttempt(value, attempt) || !['starting','running'].includes(value.status)
      || value.observationState === 'active' || result.requestId !== attempt.requestId
      || result.run.runId !== attempt.runId || result.run.generation !== attempt.generation) return
    // 迟到的安装回执不能把已超时的连接重新宣称为连接中。
    if (result.state === 'connecting' && value.observationState === 'unavailable') return
    value.observationState = result.state
    value.activityState = 'unknown'
    value.observerReasonCode = result.reasonCode
  }

  function rename(tabId: string, title: string): void {
    const value = tabs.get(tabId)
    if (!value) throw new Error('TAB_NOT_FOUND')
    const next = title.trim()
    if (!next || next.includes('\0')) throw new Error('SESSION_TITLE_REQUIRED')
    value.title = next
    value.lastActivityAt = Date.now()
  }

  function markStarting(tabId: string): void {
    const value = tabs.get(tabId)
    if (!value) throw new Error('TAB_NOT_FOUND')
    unstartedAttempts.delete(tabId)
    frozenLaunchReceipts.delete(tabId)
    pendingAttention.delete(tabId)
    clearNoticeProjection(tabId)
    if (value.status !== 'starting' || value.errorCode !== null) value.lastActivityAt = Date.now()
    value.status = 'starting'
    value.attentionState = 'none'
    value.activityState = 'unknown'
    value.observationState = 'off'
    value.errorCode = null
    delete value.observerReasonCode
    delete value.codexProgramStatus
  }

  function markUnknown(tabId: string): void {
    const value = tabs.get(tabId)
    if (!value) throw new Error('TAB_NOT_FOUND')
    unstartedAttempts.delete(tabId)
    pendingAttention.delete(tabId)
    clearNoticeProjection(tabId)
    if (value.status !== 'unknown' || value.errorCode !== 'LAUNCH_STATE_UNKNOWN') value.lastActivityAt = Date.now()
    value.status = 'unknown'
    value.attentionState = 'none'
    value.activityState = 'unknown'
    value.observationState = 'off'
    value.errorCode = 'LAUNCH_STATE_UNKNOWN'
    delete value.codexProgramStatus
    useHookStore().invalidateObservation(value)
  }

  function markError(tabId: string, code: string): void {
    const value = tabs.get(tabId)
    if (!value) throw new Error('TAB_NOT_FOUND')
    unstartedAttempts.delete(tabId)
    pendingAttention.delete(tabId)
    clearNoticeProjection(tabId)
    const next = text(code, 'ERROR_CODE_REQUIRED')
    if (value.status !== 'failed' || value.errorCode !== next) value.lastActivityAt = Date.now()
    value.status = 'failed'
    value.attentionState = 'none'
    value.activityState = 'unknown'
    value.observationState = 'off'
    value.errorCode = next
    delete value.codexProgramStatus
    useHookStore().invalidateObservation(value)
  }

  function setDiagnostic(tabId: string, code: string): void {
    const value = tabs.get(tabId)
    if (!value) throw new Error('TAB_NOT_FOUND')
    const next = text(code, 'ERROR_CODE_REQUIRED')
    if (value.errorCode !== next) value.lastActivityAt = Date.now()
    value.errorCode = next
  }

  function applyLaunchStatus(tabId: string, launch: LaunchStatus): boolean {
    const value = tabs.get(tabId)
    if (!value || !matchesNativeAttempt(value, {
      requestId: launch.requestId,
      runId: launch.run.runId,
      generation: launch.run.generation,
    })) {
      return false
    }
    unstartedAttempts.delete(tabId)
    const next = statusFromLaunch(launch)
    const ledger = noticeLedgers.get(tabId)
    if (ledger && !matchesNativeAttempt(value, ledger.attempt)) clearNoticeProjection(tabId)
    const changed = value.launchRevision === null || value.status !== next.status
      || next.errorCode !== null && value.errorCode !== next.errorCode
    value.status = next.status
    if (!['starting', 'running'].includes(next.status)) delete value.codexProgramStatus
    const pending = pendingAttention.get(tabId)
    if (next.status === 'running' && pending && matchesNativeAttempt(value, pending.attempt)) {
      value.activityState = pending.state.activity
      value.observationState = pending.state.observation
      value.attentionState = ['waiting','waiting_permission','waiting_input'].includes(pending.state.activity) ? 'needs-user' : 'none'
    } else if (next.status !== 'running') {
      value.attentionState = 'none'
      value.activityState = 'unknown'
      value.observationState = 'off'
      if (next.status !== 'starting') useHookStore().invalidateObservation(value)
    }
    if (next.status !== 'starting') pendingAttention.delete(tabId)
    const pendingNotice = pendingNotices.get(tabId)
    if (['running', 'exited', 'stopped'].includes(next.status) && pendingNotice && matchesNativeAttempt(value, pendingNotice.attempt)) {
      value.observationNotice = copyNotices(pendingNotice.state)
    } else if (!['running', 'starting', 'exited', 'stopped'].includes(next.status)) clearNoticeProjection(tabId)
    if (next.status !== 'starting') pendingNotices.delete(tabId)
    // A repeated healthy poll cannot erase a transport diagnostic or count as activity.
    if (changed) value.errorCode = next.errorCode
    value.launchRevision = launch.revision
    if (['running', 'exited', 'failed', 'cancelled'].includes(launch.phase)) {
      frozenLaunchReceipts.set(tabId, frozenIdentity(value))
    }
    if (changed) value.lastActivityAt = Date.now()
    return true
  }

  function restart(
    tabId: string,
    profile: {
      profileId: string
      profileRevision: string
      cli?: NativeCliKind
    },
    continuation?: { nativeSessionId:string; sourceSessionKey:string },
  ): NativeCliTab {
    const value = tabs.get(tabId)
    if (!value) throw new Error('TAB_NOT_FOUND')
    if (value.status === 'unknown') throw new Error('LAUNCH_STATE_UNKNOWN')
    if (value.status === 'running' || value.status === 'starting') {
      throw new Error('TAB_STILL_RUNNING')
    }
    if (profile.cli !== undefined && profile.cli !== value.cli) {
      throw new Error('PROFILE_CLI_MISMATCH')
    }
    if (value.generation >= 0xffffffff) throw new Error('GENERATION_EXHAUSTED')

    const nextProfileId = text(profile.profileId, 'PROFILE_ID_REQUIRED')
    const nextProfileRevision = revision(profile.profileRevision)
    if (continuation) {
      const nativeSessionId=text(continuation.nativeSessionId,'SESSION_ID_REQUIRED')
      const sourceSessionKey=text(continuation.sourceSessionKey,'SESSION_KEY_REQUIRED')
      value.action={kind:'resume-id',nativeSessionId};value.sourceSessionKey=sourceSessionKey
    }
    useHookStore().clearSession(value.runId)
    value.profileId = nextProfileId
    value.profileRevision = nextProfileRevision
    value.requestId = id('request')
    value.runId = id('run')
    value.generation += 1
    value.status = 'stopped'
    value.attentionState = 'none'
    value.activityState = 'unknown'
    value.observationState = 'off'
    delete value.observerReasonCode
    delete value.codexProgramStatus
    delete value.observedSessionId
    delete value.historyChangeRevision; delete value.historyTitleRevision
    value.errorCode = null
    value.launchRevision = null
    pendingAttention.delete(tabId)
    clearNoticeProjection(tabId)
    noticeLedgers.delete(tabId)
    frozenLaunchReceipts.delete(tabId)
    value.lastActivityAt = Date.now()
    unstartedAttempts.set(tabId, captureNativeAttempt(value))
    activeTabId.value = tabId
    return snapshot(value)
  }

  function close(tabId: string): void {
    const value = tabs.get(tabId)
    if (value) useHookStore().clearSession(value.runId)
    pendingAttention.delete(tabId)
    pendingNotices.delete(tabId)
    noticeLedgers.delete(tabId)
    frozenLaunchReceipts.delete(tabId)
    unstartedAttempts.delete(tabId)
    if (!tabs.delete(tabId)) return
    if (activeTabId.value === tabId) {
      activeTabId.value = tabs.keys().next().value ?? null
    }
  }

  function clear(): void {
    for (const value of tabs.values()) useHookStore().clearSession(value.runId)
    pendingAttention.clear()
    pendingNotices.clear()
    noticeLedgers.clear()
    frozenLaunchReceipts.clear()
    unstartedAttempts.clear()
    tabs.clear()
    activeTabId.value = null
  }

  return {
    tabs,
    activeTabId,
    hasUnstartedAttempt,
    hasFrozenLaunchReceipt,
    hasOwnedObservationNotice,
    create,
    tab,
    byProject,
    setActive,
    markStarting,
    markUnknown,
    markError,
    setDiagnostic,
    touch,
    applyObservation,
    applyCodexProgramStatus,
    applyObservationIdentity,
    applyObservationNotice,
    ackReplyEndNotice,
    applyObserverInstallation,
    rename,
    applyLaunchStatus,
    restart,
    close,
    clear,
  }
})
