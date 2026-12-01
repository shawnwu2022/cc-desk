import { beforeEach, afterEach, expect, it, vi } from 'vitest'
import { mount, flushPromises, type VueWrapper } from '@vue/test-utils'
import { createI18n } from 'vue-i18n'
import RemoteConnectionsView from '@/components/remote/RemoteConnectionsView.vue'
import { DESKTOP_PAIRING_PORT, type PairingSnapshot, type VerifiedPairing } from '@/components/remote/desktopPairingPort'
import en from '@/i18n/locales/en'
import { nativeObserverSetup } from '@/api/tauri'

vi.mock('@/api/tauri', () => ({ nativeObserverSetup: vi.fn() }))

vi.mock('@/stores/nativeTabs', () => ({ useNativeTabsStore: () => ({ tabs: new Map() }) }))
vi.mock('@/stores/workspace', () => ({ useWorkspaceStore: () => ({ projects: [
  { projectId: 'project-a', selectedPath: 'fixture/workspace-a', alias: { mode: 'set', value: 'Allowed workspace' }, hidden: { mode: 'inherit' } },
  { projectId: 'project-hidden', selectedPath: 'fixture/workspace-hidden', alias: { mode: 'set', value: 'Hidden workspace' }, hidden: { mode: 'set', value: true } },
] }) }))
vi.mock('@/stores/cliProfiles', () => ({ useCliProfilesStore: () => ({ selected: { codex: { id: 'profile-codex', revision: '4' }, opencode: { id: 'profile-opencode', revision: '7' }, claude: { id: 'profile-claude', revision: '8' } } }) }))
let view: VueWrapper | undefined
beforeEach(() => {
  vi.mocked(nativeObserverSetup).mockReset()
  vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval', 'Date'] })
})
afterEach(() => { view?.unmount(); view = undefined; localStorage.removeItem('cc-desk-verified-relay-address-v1'); vi.useRealTimers() })

async function mountPairing(lifetime = 20000, ordinary = false) {
  const invitation = { inviteId: 'fixture-invite', expiresUnixMs: Date.now() + lifetime }
  const initial: PairingSnapshot = { invite: invitation, pending: [], scopeChoices: [], devices: [] }
  const called: PairingSnapshot = { ...initial, pending: [{ inviteId: invitation.inviteId, requestId: 'fixture-request',
    phoneId: 'fixture-phone', phoneRelayPublicKeySec1: 'relay-key', phoneEndpointSpki: 'endpoint-key', endpointBinding: 'binding' }] }
  const current = vi.fn<VerifiedPairing['current']>().mockResolvedValue(initial)
  const approve = vi.fn<VerifiedPairing['approve']>()
  const handle: VerifiedPairing = { endpoint: 'wss://relay.test/relay', current, approve, ...(ordinary ? { startOrdinaryCatalogueRead: vi.fn() } : {}), create: vi.fn(), cancel: vi.fn(), reject: vi.fn(), revoke: vi.fn() }
  view = mount(RemoteConnectionsView, { global: {
    plugins: [createI18n({ legacy: false, locale: 'en', messages: { en } })],
    provide: { [DESKTOP_PAIRING_PORT as symbol]: { verify: async () => ({ kind: 'verified', handle }) } },
  } })
  await view.get('input').setValue(handle.endpoint)
  await view.findAll('button').find(b => b.text() === en.remotePairingVerify)!.trigger('click')
  await flushPromises()
  return { current, approve, called }
}

it('PairingInvite_AutoFindsPendingWithoutApproving_001', async () => {
  const { current, approve, called } = await mountPairing()
  current.mockResolvedValueOnce(called)
  await vi.advanceTimersByTimeAsync(3000)
  expect(current).toHaveBeenCalledTimes(2)
  expect(view!.findAll('button').some(button => button.text() === en.remotePairingApprove)).toBe(true)
  await vi.advanceTimersByTimeAsync(9000)
  expect(current).toHaveBeenCalledTimes(2)
  expect(approve).not.toHaveBeenCalled()
})

it('PairingInvite_StopsAfterExpiryAndIgnoresLateRead_002', async () => {
  const { current, called } = await mountPairing(4500)
  let finish!: (value: PairingSnapshot) => void
  current.mockReturnValueOnce(new Promise(resolve => { finish = resolve }))
  await vi.advanceTimersByTimeAsync(3000)
  expect(current).toHaveBeenCalledTimes(2)
  await vi.advanceTimersByTimeAsync(3000)
  finish(called); await flushPromises()
  expect(view!.findAll('button').some(button => button.text() === en.remotePairingApprove)).toBe(false)
  expect(current).toHaveBeenCalledTimes(2)
})


it.each([false, true])('PairingCatalogue_RequiresOneRegisteredProjectAndRefreshesAfterTheOfferCloses_%s', async ordinary => {
  const device = { phoneId: 'fixture-phone', phoneRelayPublicKeySec1: 'relay-key',
    phoneEndpointSpki: 'endpoint-key', endpointBinding: 'binding', tunnel: 'fixture-tunnel',
    sharing: 'none' as const, revocationPending: false }
  const initial: PairingSnapshot = { invite: null, pending: [], scopeChoices: [], devices: [device] }
  const offered: PairingSnapshot = { ...initial, devices: [{ ...device, sharing: 'offered' }] }
  const current = vi.fn<VerifiedPairing['current']>().mockResolvedValue(initial)
  const shareCatalogue = vi.fn<NonNullable<VerifiedPairing['shareCatalogue']>>().mockResolvedValue(offered)
  const share = vi.fn<NonNullable<VerifiedPairing['share']>>()
  const handle: VerifiedPairing = { endpoint: 'wss://relay.test/relay', current, shareCatalogue, share,
    ...(ordinary ? { startOrdinaryCatalogueRead: vi.fn() } : {}),
    approve: vi.fn(), create: vi.fn(), cancel: vi.fn(), reject: vi.fn(), revoke: vi.fn() }
  view = mount(RemoteConnectionsView, { global: {
    plugins: [createI18n({ legacy: false, locale: 'en', messages: { en } })],
    provide: { [DESKTOP_PAIRING_PORT as symbol]: { verify: async () => ({ kind: 'verified', handle }) } },
  } })
  await view.get('input').setValue(handle.endpoint)
  await view.findAll('button').find(b => b.text() === en.remotePairingVerify)!.trigger('click')
  await flushPromises()
  const button = () => view!.findAll('button').find(b => b.text() === en.remoteCatalogueStart)!
  if (ordinary) {
    expect(button()).toBeUndefined()
    await view.get('[data-toggle-advanced-sharing]').trigger('click')
  }
  expect(button().attributes('disabled')).toBeDefined()
  const options = view.findAll('select').find(control => control.find('option[value="project-a"]').exists())!
  expect(options.text()).toContain('Allowed workspace')
  expect(options.text()).not.toContain('Hidden workspace')
  await options.setValue('project-a')
  expect(button().attributes('disabled')).toBeUndefined()
  await button().trigger('click')
  await flushPromises()
  expect(shareCatalogue).toHaveBeenCalledExactlyOnceWith(device, {
    kind: 'profile', profileId: 'profile-codex', expectedProfileRevision: '4', projectIds: ['project-a'],
  })
  expect(share).not.toHaveBeenCalled()
  expect(view.text()).toContain(en.remotePairingShareOffered)
  await vi.advanceTimersByTimeAsync(3000)
  expect(current).toHaveBeenCalledTimes(2)
  expect(view.text()).not.toContain(en.remotePairingShareOffered)
  await view.findAll('select').find(control => control.find('option[value="opencode"]').exists())!.setValue('opencode')
  await view.findAll('button').find(b => b.text() === en.remoteCatalogueArchiveStart)!.trigger('click')
  await flushPromises()
  expect(shareCatalogue).toHaveBeenNthCalledWith(2, device, {
    kind: 'profile', profileId: 'profile-opencode', expectedProfileRevision: '7', projectIds: ['project-a'],
  }, 'archived')
  await vi.advanceTimersByTimeAsync(3000)
  await view.findAll('select').find(control => control.find('option[value="claude"]').exists())!.setValue('claude')
  await button().trigger('click')
  await flushPromises()
  expect(shareCatalogue).toHaveBeenNthCalledWith(3, device, {
    kind: 'profile', profileId: 'profile-claude', expectedProfileRevision: '8', projectIds: ['project-a'],
  })
  expect(share).not.toHaveBeenCalled()
})


it('PairingManagement_UsesAllEligibleSourcesWithoutSupplyingAProjectOrProfile', async () => {
  const device = { phoneId: 'fixture-phone', phoneRelayPublicKeySec1: 'relay-key',
    phoneEndpointSpki: 'endpoint-key', endpointBinding: 'binding', tunnel: 'fixture-tunnel',
    sharing: 'none' as const, revocationPending: false }
  const initial: PairingSnapshot = { invite: null, pending: [], scopeChoices: [], devices: [device] }
  const startManagement = vi.fn<NonNullable<VerifiedPairing['startManagement']>>().mockResolvedValue(initial)
  const handle: VerifiedPairing = { endpoint: 'wss://relay.test/relay', current: vi.fn().mockResolvedValue(initial),
    startManagement, approve: vi.fn(), create: vi.fn(), cancel: vi.fn(), reject: vi.fn(), revoke: vi.fn() }
  view = mount(RemoteConnectionsView, { global: {
    plugins: [createI18n({ legacy: false, locale: 'en', messages: { en } })],
    provide: { [DESKTOP_PAIRING_PORT as symbol]: { verify: async () => ({ kind: 'verified', handle }) } },
  } })
  await view.get('input').setValue(handle.endpoint)
  await view.findAll('button').find(b => b.text() === en.remotePairingVerify)!.trigger('click')
  await flushPromises()
  const manage = view.findAll('button').find(b => b.text() === en.remoteManagementStart)!
  expect(manage.attributes('disabled')).toBeUndefined()
  await manage.trigger('click')
  await flushPromises()
  expect(startManagement).toHaveBeenCalledExactlyOnceWith(device)
})

it('PairingRelayAddress_ExplainsDisabledStateAndPreservesPath', async () => {
  const verify = vi.fn().mockResolvedValue({ kind: 'declined' })
  view = mount(RemoteConnectionsView, { global: {
    plugins: [createI18n({ legacy: false, locale: 'en', messages: { en } })],
    provide: { [DESKTOP_PAIRING_PORT as symbol]: { verify } },
  } })
  const input = view.get('input')
  const hint = input.attributes('aria-describedby')
  expect(hint).toBeTruthy()
  expect(view.get('[id="' + hint + '"]').text()).toContain('wss://')
  const button = view.findAll('button').find(b => b.text() === en.remotePairingVerify)!
  await input.setValue('wss://')
  expect(button.attributes('disabled')).toBeDefined()
  expect(verify).not.toHaveBeenCalled()
  await input.setValue('  wss://relay.test/relay  ')
  expect(button.attributes('disabled')).toBeUndefined()
  await button.trigger('click')
  await flushPromises()
  expect(verify).toHaveBeenCalledExactlyOnceWith('wss://relay.test/relay')
})

it('PairingInvite_ExplicitlyPairsAndSharesOrdinaryListInOneAction', async () => {
  const { current, approve, called } = await mountPairing(20000, true)
  current.mockResolvedValueOnce(called)
  await vi.advanceTimersByTimeAsync(3000)
  expect(approve).not.toHaveBeenCalled()
  approve.mockResolvedValueOnce({ ...called, invite: null, pending: [] })
  await view!.get('[data-pair-and-share]').trigger('click')
  await flushPromises()
  expect(approve).toHaveBeenCalledExactlyOnceWith(called.pending[0], null, true)
})


it('Expired desktop setup reopens with local sharing controls and cannot start a new grant', async () => {
  const device = { phoneId: 'fixture-phone', phoneRelayPublicKeySec1: 'relay-key',
    phoneEndpointSpki: 'endpoint-key', endpointBinding: 'binding', tunnel: 'fixture-tunnel',
    sharing: 'reconnecting' as const }
  const standby = { ...device, tunnel: 'fixture-other', sharing: 'none' as const }
  const snapshot: PairingSnapshot = {
    invite: null, pending: [], scopeChoices: [], devices: [device, standby], setupExpired: true,
  }
  vi.mocked(nativeObserverSetup)
    .mockResolvedValueOnce({ kind: 'available' })
    .mockResolvedValueOnce({ kind: 'resumed', ticket: 'local-ticket', endpoint: 'wss://relay.test/relay', snapshot })
    .mockResolvedValueOnce({ kind: 'snapshot', snapshot: { ...snapshot, devices: [{ ...device, sharing: 'none' }, standby] } })
    .mockResolvedValueOnce({ kind: 'snapshot', snapshot: { ...snapshot, devices: [standby] } })
  view = mount(RemoteConnectionsView, {
    global: { plugins: [createI18n({ legacy: false, locale: 'en', messages: { en } })] },
  })
  await flushPromises()
  expect(view.text()).toContain(en.remotePairingSetupExpired)
  expect(view.text()).toContain(en.remotePairingShareReconnecting)
  expect(view.get('input').attributes('disabled')).toBeDefined()
  expect(view.find('[data-start-ordinary-catalogue]').exists()).toBe(false)
  expect(view.findAll('button').some(button => button.text() === en.remotePairingCreate)).toBe(false)
  const stop = view.findAll('button').find(button => button.text() === en.remotePairingShareStop)
  expect(stop).toBeDefined()
  await stop!.trigger('click')
  await flushPromises()
  expect(vi.mocked(nativeObserverSetup).mock.calls.map(([request]) => request)).toEqual([
    { action: 'available' },
    { action: 'resume' },
    { action: 'stopSharing', ticket: 'local-ticket' },
  ])
  expect(view.findAll('button').some(button => button.text() === en.remotePairingShareStop)).toBe(false)
  expect(view.findAll('button').some(button => button.text() === en.remotePairingVerify)).toBe(true)
  const revoke = view.findAll('button').find(button => button.text() === en.remotePairingRevoke)
  expect(revoke).toBeDefined()
  await revoke!.trigger('click')
  await flushPromises()
  expect(nativeObserverSetup).toHaveBeenLastCalledWith({
    action: 'revoke', ticket: 'local-ticket',
    target: { tunnel: device.tunnel, phoneId: device.phoneId, phoneEndpointSpki: device.phoneEndpointSpki,
      phoneRelayPublicKeySec1: device.phoneRelayPublicKeySec1, endpointBinding: device.endpointBinding },
  })
  expect(view.findAll('[data-device-label]')).toHaveLength(1)
})

it('PairingRelayAddress_SurvivesNativeOwnerLossWithoutRestoringAuthorization', async () => {
  const saved = 'wss://relay.test/relay'
  vi.mocked(nativeObserverSetup).mockImplementation(async (request) => {
    if (request.action === 'available') return { kind: 'available' }
    if (request.action === 'resume') throw new Error('REMOTE_PAIRING_LOCKED')
    if (request.action === 'verify') return { kind: 'verified', ticket: 'test-only-ticket', endpoint: saved }
    if (request.action === 'current') return { kind: 'snapshot', snapshot: { invite: null, pending: [], scopeChoices: [], devices: [] } }
  })
  const open = () => mount(RemoteConnectionsView, { global: { plugins: [createI18n({ legacy: false, locale: 'en', messages: { en } })] } })
  view = open()
  await flushPromises()
  await view.get('input').setValue(saved)
  await view.findAll('button').find(b => b.text() === en.remotePairingVerify)!.trigger('click')
  await flushPromises()
  view.unmount()
  view = undefined
  vi.mocked(nativeObserverSetup).mockClear()
  view = open()
  await flushPromises()
  expect((view.get('input').element as HTMLInputElement).value).toBe(saved)
  expect(vi.mocked(nativeObserverSetup).mock.calls.map(([request]) => request.action)).toEqual(['available', 'resume'])
  expect(view.findAll('button').some(b => b.text() === en.remotePairingCreate)).toBe(false)
})

it.each(['available', 'busy', 'revoking'] as const)('Project sharing uses only the selected pairing: %s', async mode => {
  const device = {
    phoneId: 'fixture-phone', phoneRelayPublicKeySec1: 'relay-key', phoneEndpointSpki: 'endpoint-key',
    endpointBinding: 'binding', tunnel: 'fixture-tunnel', sharing: 'none' as const,
    revocationPending: mode === 'revoking',
  }
  const other = { ...device, tunnel: 'other-tunnel', sharing: 'active' as const, revocationPending: false }
  const snapshot: PairingSnapshot = {
    invite: null, pending: [], scopeChoices: [], devices: mode === 'busy' ? [device, other] : [device],
  }
  vi.mocked(nativeObserverSetup)
    .mockResolvedValueOnce({ kind: 'available' })
    .mockResolvedValueOnce({ kind: 'resumed', ticket: 'test-ticket', endpoint: 'wss://relay.test/relay', snapshot })
    .mockResolvedValueOnce({ kind: 'snapshot', snapshot })
  view = mount(RemoteConnectionsView, {
    global: { plugins: [createI18n({ legacy: false, locale: 'en', messages: { en } })] },
  })
  await flushPromises()
  const button = view.find('[data-share-projects]')
  if (mode === 'revoking') {
    expect(button.exists()).toBe(false)
  } else {
    expect(button.exists()).toBe(true)
    expect(button.attributes('disabled') !== undefined).toBe(mode === 'busy')
    await button.trigger('click')
    await flushPromises()
  }
  if (mode === 'available') {
    expect(nativeObserverSetup).toHaveBeenLastCalledWith({
      action: 'startWorkspaceRead', ticket: 'test-ticket',
      target: { tunnel: device.tunnel, phoneId: device.phoneId, phoneEndpointSpki: device.phoneEndpointSpki,
        phoneRelayPublicKeySec1: device.phoneRelayPublicKeySec1, endpointBinding: device.endpointBinding },
    })
  } else {
    expect(vi.mocked(nativeObserverSetup).mock.calls.map(([request]) => request.action)).toEqual(['available', 'resume'])
  }
})

it('full-access desktop uses one exact approval or old-device upgrade and shows no granular controls', async () => {
  const invite = { inviteId: 'invite-full-access', expiresUnixMs: Date.now() + 20000 }
  const identity = { phoneId: 'new-phone', phoneRelayPublicKeySec1: 'new-relay-key', phoneEndpointSpki: 'new-endpoint-key', endpointBinding: 'new-binding' }
  const pending = { ...identity, inviteId: invite.inviteId, requestId: 'request-full-access' }
  const legacy = { ...identity, phoneId: 'old-phone', endpointBinding: 'old-binding', tunnel: 'old-tunnel', sharing: 'none' as const, fullAccessRecorded: false }
  const full = { ...identity, tunnel: 'new-tunnel', sharing: 'none' as const, fullAccessRecorded: true }
  const snapshot: PairingSnapshot = { invite, pending: [pending], devices: [legacy], scopeChoices: [], fullAccessPairing: true }
  vi.mocked(nativeObserverSetup)
    .mockResolvedValueOnce({ kind: 'available' })
    .mockResolvedValueOnce({ kind: 'resumed', ticket: 'full-test-ticket', endpoint: 'wss://relay.test/relay', snapshot })
    .mockResolvedValueOnce({ kind: 'snapshot', snapshot: { ...snapshot, invite: null, pending: [], devices: [legacy, full] } })
    .mockResolvedValueOnce({ kind: 'snapshot', snapshot: { ...snapshot, invite: null, pending: [], devices: [{ ...legacy, fullAccessRecorded: true }, full] } })
  view = mount(RemoteConnectionsView, {
    global: { plugins: [createI18n({ legacy: false, locale: 'en', messages: { en } })] },
  })
  await flushPromises()
  expect(view.find('[data-pair-and-share]').exists()).toBe(false)
  expect(view.find('[data-toggle-advanced-sharing]').exists()).toBe(false)
  expect(view.find('[data-toggle-terminal-sharing]').exists()).toBe(false)
  expect(view.find('[data-start-ordinary-catalogue]').exists()).toBe(false)
  expect(view.find('[data-share-projects]').exists()).toBe(false)
  expect(view.findAll('[data-upgrade-full-access]')).toHaveLength(1)
  await view.get('[data-approve-full-access]').trigger('click')
  await flushPromises()
  expect(nativeObserverSetup).toHaveBeenLastCalledWith({ action: 'approveFullAccess', ticket: 'full-test-ticket', target: pending })
  expect(view.text()).toContain(en.remotePairingFullAccessRecorded)
  await view.get('[data-upgrade-full-access]').trigger('click')
  await flushPromises()
  expect(nativeObserverSetup).toHaveBeenLastCalledWith({
    action: 'upgradeFullAccess', ticket: 'full-test-ticket', target: {
      tunnel: legacy.tunnel, phoneId: legacy.phoneId, phoneEndpointSpki: legacy.phoneEndpointSpki,
      phoneRelayPublicKeySec1: legacy.phoneRelayPublicKeySec1, endpointBinding: legacy.endpointBinding,
    },
  })
  expect(view.find('[data-upgrade-full-access]').exists()).toBe(false)
  expect(view.findAll('button').filter(b => b.text() === en.remotePairingRevoke)).toHaveLength(2)
})
