import { expect, it, vi } from 'vitest'
import { createPinia } from 'pinia'
import { createI18n } from 'vue-i18n'
import { mount, flushPromises } from '@vue/test-utils'
import SettingsView from '@/components/settings/SettingsView.vue'
import en from '@/i18n/locales/en'

vi.mock('@/components/remote/RemoteConnectionsView.vue', () => {
  throw new Error('internal-chunk-detail')
})

it('explains a failed Remote Connections load without showing internal errors', async () => {
  const wrapper = mount(SettingsView, { attachTo: document.body, global: {
    plugins: [createPinia(), createI18n({ legacy: false, locale: 'en', messages: { en } })],
    stubs: { GeneralSection: true, UpdateSection: true, AboutSection: true, ShortcutsSection: true },
    config: { errorHandler: () => {} },
  } })
  try {
    await wrapper.get('[data-settings-section="remote"]').trigger('click')
    await vi.dynamicImportSettled()
    await flushPromises()
    const message = wrapper.get('[data-remote-settings-load-error][role="status"]')
    expect(message.isVisible()).toBe(true)
    expect(message.text()).toContain('Could not load Remote Connections.')
    expect(wrapper.html()).not.toContain('internal-chunk-detail')
    expect(wrapper.find('[data-remote-settings-loading]').exists()).toBe(false)
    await wrapper.get('[data-settings-section="general"]').trigger('click')
    expect(message.isVisible()).toBe(false)
  } finally {
    wrapper.unmount()
  }
})
