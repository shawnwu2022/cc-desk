import { afterEach, expect, it, vi } from 'vitest'
import { flushPromises, mount } from '@vue/test-utils'
import { createI18n } from 'vue-i18n'
import ActivityDiagnosticsPanel from '@/components/settings/ActivityDiagnosticsPanel.vue'
import { activityDiagnostics } from '@/utils/activityDiagnostics'
import en from '@/i18n/locales/en'

const { clipboard, emptySnapshot, snapshot } = vi.hoisted(() => {
  const emptySnapshot = () => ({ state: 'snapshot', report: { dropped: 0, events: [] } })
  return { clipboard: vi.fn(async (_text: string) => {}), emptySnapshot, snapshot: vi.fn(async () => emptySnapshot()) }
})
let finishSnapshot: ((report: ReturnType<typeof emptySnapshot>) => void) | undefined
vi.mock('@tauri-apps/plugin-clipboard-manager', () => ({ writeText: clipboard }))
vi.mock('@/api/tauri', () => ({
  controlActivityDiagnostics: async ({ action }: { action: string }) => action === 'start'
    ? { state: 'started', grant: '0'.repeat(32) }
    : action === 'stop' ? { state: 'stopped' } : snapshot(),
}))

afterEach(() => activityDiagnostics.disable())

it('ActivityDiagnostics_Settings_004 toggles and copies only displayed snapshot', async () => {
  const wrapper = mount(ActivityDiagnosticsPanel, {
    props: { active: true },
    global: { plugins: [createI18n({ legacy: false, locale: 'en', messages: { en } })] },
  })
  try {
    const [toggle, preview] = wrapper.findAll('button')
    expect(toggle.attributes('aria-pressed')).toBe('false')
    await toggle.trigger('click')
    await flushPromises()
    const operation = activityDiagnostics.start('archive', 'codex')!
    await preview.trigger('click')
    await flushPromises()
    expect(clipboard).not.toHaveBeenCalled()
    const shown = wrapper.get('pre').element.textContent
    operation.record('adapter', 'ok')
    await wrapper.findAll('button')[2].trigger('click')
    await flushPromises()
    expect(clipboard).toHaveBeenCalledExactlyOnceWith(shown)
    await toggle.trigger('click')
    await flushPromises()
    expect(toggle.attributes('aria-pressed')).toBe('false')
    operation.record('list', 'ok')
    expect(activityDiagnostics.snapshot().events.map(e => e.stage)).toEqual(['ui','adapter'])
  } finally {
    wrapper.unmount()
  }
})

it('refreshes the report even when the user copies the previous preview while it is loading', async () => {
  clipboard.mockClear()
  const wrapper = mount(ActivityDiagnosticsPanel, {
    props: { active: true },
    global: { plugins: [createI18n({ legacy: false, locale: 'en', messages: { en } })] },
  })
  const [toggle, preview] = wrapper.findAll('button')
  try {
    await toggle.trigger('click')
    await flushPromises()
    const operation = activityDiagnostics.start('archive', 'codex')!
    await preview.trigger('click')
    await flushPromises()
    const first = wrapper.get('pre').text()
    operation.record('adapter', 'ok')
    snapshot.mockImplementationOnce(() => new Promise(resolve => { finishSnapshot = resolve }))
    await preview.trigger('click')
    expect(preview.attributes('disabled')).toBeDefined()
    await wrapper.findAll('button')[2].trigger('click')
    expect(clipboard).toHaveBeenCalledExactlyOnceWith(first)
    expect(finishSnapshot).toBeTypeOf('function')
    finishSnapshot?.(emptySnapshot())
    await flushPromises()
    const refreshed = wrapper.get('pre').text()
    expect(refreshed).not.toBe(first)
    expect(refreshed).toContain('"stage": "adapter"')
    expect(wrapper.text()).not.toContain(en.diagnosticsCopied)
  } finally {
    finishSnapshot?.(emptySnapshot())
    finishSnapshot = undefined
    await toggle.trigger('click')
    await flushPromises()
    wrapper.unmount()
  }
})
