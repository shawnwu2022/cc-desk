import { readFileSync } from 'node:fs'
import { expect, it } from 'vitest'

it('AndroidSessionBrowser_RefreshKeepsSearchMountedAndKeepsAccessGates_001', () => {
  const main = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
  const home = readFileSync('android-client/src/cn/ccdesk/android/RemoteHomeView.java', 'utf8')
  expect(main.includes('sessionBrowser.refresh()')).toBe(true)
  expect(main.includes('SessionTitleFilter.matchesTitle(query, offer.label)')).toBe(true)
  expect(main.includes('SessionTitleFilter.matchesTitle(query, session.title)')).toBe(true)
  expect(main.includes('SessionTitleFilter.matches(query, name, session.text)')).toBe(false)
  expect(main.includes('if (!canUseDesktop(desktop))')).toBe(true)
  expect(home.includes('WindowInsets.Type.ime()')).toBe(true)
})

it('AndroidSessionBrowser_RecreationSavesOnlyNavigationState_002', () => {
  const main = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
  expect(main).toMatch(/showingSettings = state != null && state\.getBoolean\(HOME_SETTINGS, false\)/)
  expect(main).toMatch(/showingProjects = !showingSettings && state != null && state\.getBoolean\(HOME_PROJECTS, false\)/)
  expect(main).toMatch(/showingSessions = !showingSettings && !showingProjects && \(state == null \|\| state\.getBoolean\(HOME_SESSIONS, true\)\)/)
  const save = main.match(/void onSaveInstanceState\(Bundle state\) \{([^}]+)\}/)?.[1]
  expect(save?.trim().replace(/\s+/g, ' ')).toBe('super.onSaveInstanceState(state); state.putBoolean(HOME_SESSIONS, showingSessions); if (showingSessions && sessionBrowser != null) state.putString(HOME_SESSION_FILTER, sessionBrowser.filter.name()); state.putBoolean(HOME_SETTINGS, showingSettings); if (showingSettings) state.putString(HOME_SETTINGS_RETURN, settingsReturn.name()); state.putBoolean(HOME_PROJECTS, showingProjects);')
  expect(main).toContain('search.setSaveEnabled(false)')
  expect(main).toContain('FLAG_SECURE')
})


it('AndroidSessionBrowser_PartialCoverageIsShownWithAndWithoutMatches_002', () => {
  const main = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
  expect(main).toContain('coverage.isPartial()')
  expect(main).toContain('只搜索已读取的标题')
  expect(main).toContain('设备未连接或列表不可用')
  expect(main).toContain('设备的配对凭据未验证')
  expect(main).toContain('设备正在读取或连接')
  expect(main).toContain('已读取的标题中没有匹配')
  expect(main).toContain('if (!canRefreshRow(row)) continue;')
})

it('AndroidSessionBrowser_AutomaticCatalogueDoesNotAdvertiseAnApproval_003', () => {
  const owner = readFileSync('android-client/native/src/android_shares.rs', 'utf8')
  const ordinary = owner.slice(owner.indexOf('verify_catalogue_route_offer_for('), owner.indexOf('if input.mode == ListMode::Archived {'))
  expect(ordinary).toContain('fetch_published_catalogue(')
  expect(ordinary).not.toContain('Phase::Waiting')
})

it('AndroidSessionBrowser_RelayWithoutRouteDoesNotPretendTheSessionListIsEmpty', () => {
  const owner = readFileSync('android-client/native/src/android_shares.rs', 'utf8')
  const legacy = owner.slice(owner.indexOf('let selection = rt.block_on(async'))
  expect(legacy).not.toContain('Phase::Offers(vec![],')
  expect(owner).toMatch(/matches!\(&first, Some\(Ok\(PhoneShareResponse::SharesEmpty \{ \.\. \}\)\)\)[\s\S]*?provider\.retire\(\)[\s\S]*?publish\(&p, &stop, Phase::CataloguePreparing\)/)
})

it('AndroidSessionBrowser_SystemRecolorReusesOnlyLiveMatchingWorkbenchState', () => {
  const main = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
  const change = main.slice(main.indexOf('public void onConfigurationChanged('), main.indexOf('protected void onSaveInstanceState'))
  expect(change).toMatch(/active && projectionForeground && showingSessions && lastHomeSessions/)
  expect(change).toContain('home.root.isAttachedToWindow()')
  expect(change).toContain('renderWithPaletteSource(previous)')
  const workbench = main.slice(main.indexOf('class WorkbenchScope'), main.indexOf('private void toggleSearch()'))
  expect(workbench).toContain('!canUseDesktop(row) || backend.state(row) != DesktopBackend.State.CATALOGUE_READY')
  expect(workbench).toContain('!archived.equals(other.archived)')
  expect(main).toContain('scope.matches(paletteSource.renderedScope)')
  expect(workbench).toContain('filter = restore == null ? restoredSessionFilter : restore.filter')
  expect(workbench).toContain('search.setText(restore.search.getText().toString())')
  expect(main).toContain('expectedScope.matches(workbenchScope(browser.rows))')
  expect(main).toContain('if (wasDark != useDarkPalette()) recreate()')
})

it('AndroidSessionBrowser_QueuedScrollBelongsToLatestForegroundResult', () => {
  const main = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
  const paint = main.slice(main.indexOf('private boolean canRestoreScroll('), main.indexOf('flatCatalogueSources(DesktopBackend.Desktop chosen) {'))
  expect(paint).toMatch(/active && projectionForeground && home == page && sessionBrowser == this\s+&& scrollResultGeneration == generation/)
  expect(paint).toMatch(/alreadyPainted\(sources, query, filter\)\) \{\s+if \(!preserveScroll\) scrollResultGeneration\+\+;\s+return;/)
  expect(paint).toContain('long generation = ++scrollResultGeneration')
  expect(paint).toContain('preserveScroll && projectionForeground && savedScroll > 0')
  expect(paint).toContain('canRestoreScroll(page, generation)')
  expect(main).toContain('browser.canRestoreScroll(shown, generation)')
  const onStop = main.slice(main.indexOf('protected void onStop()'), main.indexOf('private void stopManagementViews()'))
  expect(onStop).toContain('sessionBrowser.scrollResultGeneration++')
  const refresh = main.slice(main.indexOf('void refresh()'), main.indexOf('private void setToolbarVisible('))
  expect(refresh).toMatch(/catch \(IOException denied\) \{[\s\S]*?scrollResultGeneration\+\+/)
})

it('AndroidSessionBrowser_DeviceAliasIsNormalizedOncePerFallbackRender', () => {
  const main = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
  const fallback = main.slice(main.indexOf('private boolean renderDesktop('), main.indexOf('private boolean isCurrentManaged('))
  expect(fallback).toContain('boolean nameMatches = SessionTitleFilter.matches(query, name, null);')
  expect(fallback.match(/SessionTitleFilter\.matches\(query, name, /g)).toHaveLength(1)
  expect(fallback.match(/SessionTitleFilter\.matchesTitle\(query, /g)).toHaveLength(7)
  expect(fallback).toContain('(!nameMatches && !SessionTitleFilter.matchesTitle(query, row.title))')
  expect(fallback).not.toContain('matchesTitle(query, session.text)')
})

it('AndroidSessionBrowser_HistoryStateLossReplacesLoadingWithoutPaintingStalePage', () => {
  const main = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
  const history = main.slice(main.indexOf('private void requestTranscriptPage('), main.indexOf('private boolean renderDesktop('))
  expect(history).toMatch(/if \(transcriptDialog != dialog \|\| !dialog\.isShowing\(\) \|\| !projectionForeground\) return;/)
  const unavailable = history.match(/if \(!canUseDesktop\(desktop\) \|\| backend\.state\(desktop\) != DesktopBackend\.State\.CATALOGUE_READY\) \{([^}]+)\}/)?.[1]
  expect(unavailable).toContain('entries.removeAllViews();')
  expect(unavailable).toContain('刷新会话列表后重试')
  expect(unavailable).toContain('return;')
  expect(history.indexOf('刷新会话列表后重试')).toBeLessThan(history.indexOf('page.messages'))
  expect(history).toMatch(/next\.setOnClickListener\(v -> requestTranscriptPage\(dialog, scroll, entries, notice,\s+refresh, desktop, row, offset, displayedOffset\)\);/)
})

it('AndroidProjects_CurrentSourceDoesNotClearOrReloadItsList', () => {
  const main = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
  const choice = main.slice(main.indexOf('private static boolean sameProjectDesktop('), main.indexOf('private boolean useDarkPalette('))
  expect(choice).toMatch(/current\.localId\.equals\(candidate\.localId\)[\s\S]*current\.hostId\.equals\(candidate\.hostId\)[\s\S]*current\.relay\.equals\(candidate\.relay\)/)
  expect(choice).toMatch(/DesktopBackend\.State\.REVOKED\) return;\s+if \(sameProjectDesktop\(projectDesktop, target\)\) return;\s+clearProjectPage\(\);/)
  expect(choice).toMatch(/projectDesktop = target;\s+render\(\);\s+if \(backend\.projectReadState\(target\) == NativeDesktopBackend\.ProjectReadState\.IDLE\)\s+backend\.loadProjects\(target, identities\);/)
})

it('AndroidSessionBrowser_TranscriptFailureCanRefreshTheSameCatalogueAndReselect', () => {
  const main = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
  const history = main.slice(main.indexOf('private void requestTranscriptPage('), main.indexOf('private boolean renderDesktop('))
  expect(history).toContain('boolean archived = backend.archiveCatalogue(desktop);')
  expect(history).toMatch(/if \(page == null\) \{[\s\S]*?refresh\.setOnClickListener\(v -> refreshTranscriptCatalogue\(dialog, desktop, archived\)\);\s+refresh\.setVisibility\(android\.view\.View\.VISIBLE\);/)
  expect(history).toMatch(/if \(transcriptDialog != dialog \|\| !projectionForeground \|\| !showingSessions\s+\|\| !canUseDesktop\(desktop\)\) return;\s+closeTranscript\(\);\s+if \(archived\) loadArchived\(desktop\);\s+else refreshDesktop\(desktop\);/)
  expect(history).toContain('previous.setText("上一页");')
})

it('AndroidSessionBrowser_StaleSelectionStopsBeforeDispatchAndExplainsReselection', () => {
  const main = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
  const menu = main.slice(main.indexOf('private void showCatalogueActions('), main.indexOf('private void openTranscript('))
  expect(menu).toContain('if (!currentCatalogueActionTarget(desktop, row)) return;')
  expect(menu).toMatch(/\(\) ->\s+dispatchCatalogueAction\(desktop, row, action, null\)/)
  expect(menu).toMatch(/title ->\s+dispatchCatalogueAction\(desktop, row, action, title\)/)
  expect(menu).toMatch(/if \(!currentCatalogueActionTarget\(desktop, row\)\) return;[\s\S]*?backend\.executeCatalogueAction/)
  expect(menu).toMatch(/if \(backend\.catalogueRows\(desktop\)\.contains\(row\)\) return true;\s+showCatalogueActionNotDispatched\(desktop\);/)
  expect(menu).toContain('操作未执行，请刷新列表后重选。')
  expect(menu.match(/backend\.executeCatalogueAction\(/g)).toHaveLength(1)
})

it('AndroidSessionBrowser_QueuedStaleActionReportsBeforeAnyRemoteCall', () => {
  const backend = readFileSync('android-client/src/cn/ccdesk/android/NativeDesktopBackend.java', 'utf8')
  const gate = backend.slice(backend.indexOf('java.util.function.BooleanSupplier foreground, Runnable notDispatched'), backend.indexOf('c.requestedManagementReference = picked'))
  expect(gate).toMatch(/!c\.catalogue\.contains\(picked\)\)\) \{\s*if \(notDispatched != null\) activity\.runOnUiThread\(notDispatched\);\s*return;/)
  const main = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
  expect(main).toMatch(/if \(epoch == catalogueForegroundEpoch && java\.util\.Objects\.equals\(scope, selected\)\)\s*showCatalogueActionNotDispatched\(desktop\);/)
})

it('automatic catalogue reads preserve an explicit archive request even when it is preparing', () => {
  const ui = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
  const backend = readFileSync('android-client/src/cn/ccdesk/android/NativeDesktopBackend.java', 'utf8')
  const start = ui.indexOf('private boolean canAutomaticallyReadCatalogue')
  const end = ui.indexOf('private void refreshDesktop', start)
  const automatic = ui.slice(start, end)
  expect(automatic).toContain('!backend.archiveCatalogueRequested(desktop)')
  expect(automatic.match(/readOrdinaryAutomatically\(row\)/g)).toHaveLength(4)
  expect(automatic).not.toContain('refreshDesktop(row)')
  const request = backend.slice(backend.indexOf('private void loadShares(Desktop desktop, IdentityProvider keys, boolean archived, boolean management,'), backend.indexOf('private void schedule'))
  expect(request).toMatch(/if \(foreground != null\) \{[\s\S]*\|\| c\.archiveCatalogue \|\| c\.readingProjects\) return;/)
})

it('uses the visible archive scope for both toolbar and pull-to-refresh', () => {
  const ui = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
  expect(ui).toContain('browser::refreshSelected')
  expect(ui).toContain('this::refreshSelected')
  const refresh = ui.slice(ui.indexOf('private void refreshSelected()'), ui.indexOf('void refresh()'))
  expect(refresh).toMatch(/if \(!canRefreshRow\(row\)\) continue;\s*if \(backend\.archiveCatalogueRequested\(row\)\) loadArchived\(row\);\s*else refreshDesktop\(row\);/)
})

it('keeps the currently displayed history page until a replacement succeeds', () => {
  const ui = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
  const history = ui.slice(ui.indexOf('private void requestTranscriptPage('), ui.indexOf('private void refreshTranscriptCatalogue('))
  expect(history).toMatch(/notice\.setText\("正在读取这段会话…"\);/)
  expect(history.slice(0, history.indexOf('backend.readHistory'))).not.toContain('entries.removeAllViews()')
  expect(history).toMatch(/if \(page == null\) \{\s*notice\.setText[\s\S]*?return;\s*\}\s*entries\.removeAllViews\(\);\s*scroll\.scrollTo\(0, 0\);/)
})

it('queues the selected desktop before prefetched peer catalogues', () => {
  const ui = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
  const gate = ui.slice(ui.indexOf('private void reconcileOrdinaryCatalogue()'), ui.indexOf('private void readOrdinaryAutomatically('))
  expect(gate.match(/for \(DesktopBackend\.Desktop row : ordinaryReadOrder\(\)\)/g) ?? []).toHaveLength(2)
  expect(gate).toContain('loadInitialOrdinarySessions(rows);')
  const order = ui.slice(ui.indexOf('private List<DesktopBackend.Desktop> ordinaryReadOrder()'), ui.indexOf('private void reconcileOrdinaryCatalogue()'))
  expect(order).toMatch(/if \(selected == null\) return rows;[\s\S]*rows\.get\(i\)\.localId\.equals\(selected\)[\s\S]*ordered\.add\(0, ordered\.remove\(i\)\)/)
})

it('reports an explicit project refresh blocked by an existing operation without clearing the cached list', () => {
  const ui = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
  const backend = readFileSync('android-client/src/cn/ccdesk/android/NativeDesktopBackend.java', 'utf8')
  expect(ui).toContain('refreshVisibleProjects(target)')
  const loader = backend.slice(backend.indexOf('void loadProjects('), backend.indexOf('private void startProjectRead('))
  expect(loader).toMatch(/if \(c\.share != 0 \|\| c\.observer != 0\) \{[\s\S]*activity\.runOnUiThread\(busy\);\s*return;\s*\}\s*c\.projects = Collections\.emptyList\(\);/)
})

it('restores only the lifecycle chip when Android recreates the active session page', () => {
  const ui = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
  const save = ui.slice(ui.indexOf('protected void onSaveInstanceState('), ui.indexOf('public void onDestroy('))
  expect(save).toMatch(/if \(showingSessions && sessionBrowser != null\)\s*state\.putString\(HOME_SESSION_FILTER, sessionBrowser\.filter\.name\(\)\);/)
  expect(save).not.toMatch(/search|transcript|catalogue/i)
  expect(ui).toMatch(/if \(showingSessions && state != null\)\s*restoredSessionFilter = WorkbenchFilter\.fromSavedName\(state\.getString\(HOME_SESSION_FILTER\)\);/)
  expect(ui).toMatch(/filter = restore == null \? restoredSessionFilter : restore\.filter;\s*restoredSessionFilter = WorkbenchFilter\.ALL;/)
})

it('AndroidSessionBrowser_LocalManagementSubmitRefusalDoesNotWaitOrReportNetworkFailure', () => {
  const backend = readFileSync('android-client/src/cn/ccdesk/android/NativeDesktopBackend.java', 'utf8')
  const submit = backend.slice(backend.indexOf('private void submitManagedMetadata('), backend.indexOf('private static List<ManagementItem> parseManagementRows('))
  expect(submit).toMatch(/if \(!nativeSubmitManagement\(c\.share, item\.reference, action\)\) \{\s*finishUndispatchedManagement\(c\);\s*return;\s*\}/)
  expect(submit.indexOf('finishUndispatchedManagement(c)')).toBeLessThan(submit.indexOf('c.state = State.MANAGEMENT_WAITING'))
  expect(submit).toMatch(/private void finishUndispatchedManagement[\s\S]*?c\.managementOutcome = MobileManagementReceipt\.SELECTION_CHANGED;\s*stopObserver\(c, State\.DISCONNECTED\);/)
  expect(submit.match(/nativeSubmitManagement\(/g)).toHaveLength(1)
})

it('AndroidSessionBrowser_RejectedSelectedActionRereadsOnlyItsVisibleOrdinaryCatalogue', () => {
  const main = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
  const backend = readFileSync('android-client/src/cn/ccdesk/android/NativeDesktopBackend.java', 'utf8')
  const action = main.slice(main.indexOf('private void dispatchCatalogueAction('), main.indexOf('private void openTranscript('))
  expect(action).toMatch(/active && showingSessions && projectionForeground && controlPanel == null[\s\S]*?epoch == catalogueForegroundEpoch[\s\S]*?Objects\.equals\(scope, selected\)[\s\S]*?canUseDesktop\(desktop\)[\s\S]*?canAutomaticallyReadCatalogue\(desktop\)[\s\S]*?State\.DISCONNECTED[\s\S]*?readOrdinaryAutomatically\(desktop\)/)
  const rejected = backend.slice(backend.indexOf('private void finishUndispatchedManagement('), backend.indexOf('private static List<ManagementItem> parseManagementRows('))
  expect(rejected).toMatch(/Runnable callback = c\.catalogueActionNotDispatched;[\s\S]*?stopObserver\(c, State\.DISCONNECTED\);[\s\S]*?if \(callback != null\) activity\.runOnUiThread\(callback\);/)
  expect(rejected).not.toContain('nativeSubmitManagement')
  const cleanup = backend.slice(backend.indexOf('private void stopObserver(Connection c, State terminal)'), backend.indexOf('private void changed()'))
  expect(cleanup).toContain('c.catalogueActionNotDispatched = null;')
})

it('keeps the previous successful page navigable after a later transcript page fails', () => {
  const main = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
  const history = main.slice(main.indexOf('private void requestTranscriptPage('), main.indexOf('private void refreshTranscriptCatalogue('))
  expect(history).toContain('int offset, int displayedOffset')
  const failed = history.slice(history.indexOf('if (page == null)'), history.indexOf('scroll.scrollTo(0, 0)'))
  expect(failed).toContain('row, offset, displayedOffset')
  expect(failed).toContain('previous.setEnabled(displayedOffset > 0)')
  expect(failed).toContain('displayedOffset - NativeDesktopBackend.HISTORY_PAGE_SIZE, displayedOffset')
  expect(failed).toContain('refresh.setVisibility(android.view.View.VISIBLE)')
  expect(failed).not.toContain('previous.setText("刷新列表")')
})

it('rereads a disconnected selected desktop on return after queued view cleanup', () => {
  const ui = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
  const onStart = ui.slice(ui.indexOf('protected void onStart()'), ui.indexOf('protected void onStop()'))
  expect(onStart).toMatch(/boolean returned = returnedFromStop;[\s\S]*?backend\.afterProjectReset\(\(\) -> \{[\s\S]*?epoch != projectForegroundEpoch\) return;[\s\S]*?refreshOrdinarySessionsOnReturn\(returned\);[\s\S]*?\}\);/)
  expect(onStart.match(/refreshOrdinarySessionsOnReturn\(returned\)/g)).toHaveLength(1)
  const refresh = ui.slice(ui.indexOf('private void refreshOrdinarySessionsOnReturn('), ui.indexOf('protected void onStart()'))
  expect(refresh).toMatch(/if \(!canUseDesktop\(row\) \|\| !canAutomaticallyReadCatalogue\(row\)[\s\S]*?selected != null && !selected\.equals\(row\.localId\)\)\) continue;/)
  expect(refresh).toMatch(/if \(state == DesktopBackend\.State\.DISCONNECTED && initialSessionLoads\.contains\(row\.localId\)\)\s+readOrdinaryAutomatically\(row\);/)
})

it('lets a readable catalogue title open history without dispatching a management action', () => {
  const main = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
  const home = readFileSync('android-client/src/cn/ccdesk/android/RemoteHomeView.java', 'utf8')
  const entry = main.slice(main.indexOf('private void renderCatalogueEntry('), main.indexOf('private String sessionLocation('))
  expect(entry).toMatch(/Runnable openHistory = row\.readable\(\) \? \(\) -> \{\s*if \(currentCatalogueActionTarget\(desktop, row\)\) openTranscript\(desktop, row\);\s*\} : null;/)
  expect(entry).not.toContain('dispatchCatalogueAction')
  const line = home.slice(home.indexOf('Runnable openHistory, Runnable openActions)'), home.indexOf('void sessionSheet('))
  expect(line).toMatch(/if \(openHistory != null\) \{[\s\S]*labels\.setOnClickListener\(view -> openHistory\.run\(\)\);/)
  expect(line).toMatch(/if \(openActions != null\) \{[\s\S]*compactAction\(row, .*openActions\);/)
})

it('checks local history completion quickly at first, then returns to standard polling', () => {
  const backend = readFileSync('android-client/src/cn/ccdesk/android/NativeDesktopBackend.java', 'utf8')
  const start = backend.indexOf('void readHistory(')
  const route = backend.slice(start, backend.indexOf('private void closeHistory(', start))
  expect(route).toContain('scheduleHistoryPoll(c, owner, completion, 0)')
  expect(route).toContain('int remaining = FAST_HISTORY_POLLS - fastPollsDone')
  expect(route).toContain('executor.schedule(poll, FAST_HISTORY_POLL_MS, TimeUnit.MILLISECONDS)')
  expect(route).toContain('else schedule(poll)')
  expect(route).toMatch(/if \(state == 1 \|\| state == 4\) \{\s*scheduleHistoryPoll\(c, owner, completion, fastPollsDone\);/)
  expect(route.match(/nativeLoadHistory\(/g)).toHaveLength(1)
  expect(route).toMatch(/!c\.readingHistory \|\| c\.share != owner \|\| !verified\(c\.desktop\)/)
})

it('keeps only the history dialog shell when the desktop disconnects transiently', () => {
  const ui = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
  const render = ui.slice(ui.indexOf('private void renderWithPaletteSource'), ui.indexOf('private void renderWithPaletteSource') + 1000)
  expect(render).toMatch(/state == DesktopBackend\.State\.DISCONNECTED \|\| state == DesktopBackend\.State\.UNAVAILABLE/)
  expect(render).toContain('suspendTranscript.run()')
  expect(ui).toContain('dialog.setTitle("会话历史")')
  expect(render).toContain('else if (state != DesktopBackend.State.CATALOGUE_READY) closeTranscript();')
  const offline = ui.slice(ui.indexOf('suspendTranscript = () -> {'), ui.indexOf('dialog.setOnDismissListener', ui.indexOf('suspendTranscript = () -> {')))
  expect(offline).toContain('entries.removeAllViews()')
  expect(offline.match(/setEnabled\(false\)/g)).toHaveLength(2)
  expect(offline).toContain('refreshTranscriptCatalogue(dialog, desktop, archived)')
  expect(offline).not.toContain('backend.readHistory')
})

it('keeps an unchanged ordinary single-desktop catalogue without changing its layout', () => {
  const main = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
  const paint = main.slice(main.indexOf('private void renderResults('), main.indexOf('private boolean renderGlobalCatalogue('))
  expect(paint).toContain('flatCatalogueSources(chosen)')
  expect(paint).toContain('boolean flat = chosen == null && sources != null;')
  expect(paint).toContain('paintedFlat == flat && flatCatalogue.alreadyPainted(sources, query, filter)')
  expect(paint).toMatch(/for \(DesktopBackend\.Desktop desktop : chosen == null \? rows : java\.util\.Collections\.singletonList\(chosen\)\)/)
  expect(paint).toMatch(/if \(sources != null && complete\) \{\s*flatCatalogue\.remember\(sources, query, filter\);\s*paintedFlat = flat;/)
})

it('keeps ready ordinary computers in the aggregate list while other computers use their own state cards', () => {
  const main = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
  const paint = main.slice(main.indexOf('private void renderResults('), main.indexOf('private boolean renderGlobalCatalogue('))
  expect(paint).toContain('if (flat && aggregateLocalIds.contains(row.localId)) continue;')
  expect(paint).toContain('boolean complete = !flat || sources.size() == rows.size();')
  expect(paint).toContain('if (chosen != null) return null;')
  expect(paint).toContain('return sources.isEmpty() ? null : sources;')
})

it('AndroidSessionBrowser_InvalidRenameKeepsEditorOpenWithoutInvokingDesktop', () => {
  const main = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
  const rename = main.slice(main.indexOf('private void askSessionTitle('), main.indexOf('private void openControl('))
  expect(rename).toContain('.setPositiveButton("保存", null).create()')
  expect(rename).toContain('getButton(AlertDialog.BUTTON_POSITIVE)')
  expect(rename).toMatch(/if \(value\.isEmpty\(\)\) \{\s*title\.setError\([^\n]+\);\s*return;\s*\}/)
  expect(rename).toMatch(/if \(value\.getBytes\(java\.nio\.charset\.StandardCharsets\.UTF_8\)\.length > 256\) \{\s*title\.setError\([^\n]+\);\s*return;\s*\}/)
  expect(rename).toMatch(/dialog\.dismiss\(\);\s*apply\.accept\(value\);/)
  expect(rename).not.toContain('LengthFilter(256)')
})
