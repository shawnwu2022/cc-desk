import { expect, it, vi } from 'vitest'
import { createPinia } from 'pinia'
import { createI18n } from 'vue-i18n'
import { mount, flushPromises } from '@vue/test-utils'
import SettingsView from '@/components/settings/SettingsView.vue'
import en from '@/i18n/locales/en'

const deferred = vi.hoisted(() => {
  let resolve!: () => void
  const wait = new Promise<void>(done => { resolve = done })
  return { wait, resolve }
})
vi.mock('@/components/remote/RemoteConnectionsView.vue', async () => {
  await deferred.wait
  const { h } = await import('vue')
  return { __esModule: true, default: { render: () => h('section', { 'data-remote-connections': '' }, 'Remote panel') } }
})

it('announces loading only on the selected Remote Connections page', async () => {
  const wrapper = mount(SettingsView, { attachTo: document.body, global: {
    plugins: [createPinia(), createI18n({ legacy: false, locale: 'en', messages: { en } })],
    stubs: { GeneralSection: true, UpdateSection: true, AboutSection: true, ShortcutsSection: true },
  } })
  try {
    expect(wrapper.find('[data-remote-settings-loading]').exists()).toBe(false)
    await wrapper.get('[data-settings-section="remote"]').trigger('click')
    expect(wrapper.get('[data-remote-settings-loading][role="status"]').isVisible()).toBe(true)
    expect(wrapper.find('[data-remote-connections]').exists()).toBe(false)
    await wrapper.get('[data-settings-section="general"]').trigger('click')
    expect(wrapper.get('[data-remote-settings-loading]').isVisible()).toBe(false)
    await wrapper.get('[data-settings-section="remote"]').trigger('click')
    deferred.resolve()
    await vi.dynamicImportSettled()
    await flushPromises()
    expect(wrapper.get('[data-remote-connections]').isVisible()).toBe(true)
    expect(wrapper.find('[data-remote-settings-loading]').exists()).toBe(false)
  } finally {
    deferred.resolve()
    wrapper.unmount()
  }
})
