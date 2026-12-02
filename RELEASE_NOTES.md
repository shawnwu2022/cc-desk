# Release highlights

[简体中文](RELEASE_NOTES_CN.md). Major user-facing changes only. See [CHANGELOG.md](CHANGELOG.md) for the complete engineering history.

<!-- Generated from docs/release-notes.json by node scripts/release-notes.js docs. -->

## [0.28.0-rc.26]

Android session recovery and clearer status

- When the saved device list becomes readable again, the app retries verification of the original pairing without asking you to pair again.
- The app reports an unsuccessful manual pairing check and keeps the saved pairing record.
- Session browsing keeps the selected lifecycle filter when Android recreates the screen. Search text and session contents are not saved.
- If a selected session action is confirmed not sent, the app can reread the session list for that desktop without retrying the action.
- Test channel only. Physical-device reconnect, history opening and live status synchronization remain unverified.

## [0.28.0-rc.25]

Android remote session recovery

- If history cannot be opened, refresh the current session list before choosing the session again.
- When a session changed before Rename or Close was sent, the app now explains that the action was not sent.
- A saved device can recheck its original local pairing receipt without pairing again.
- Test channel only. Opening sessions, live status and reconnect are not yet verified on a physical handset.

## [0.28.0-rc.24]

Desktop settings fixes

- Remote Connections now shows loading or an error instead of a blank or endlessly loading panel.
- Copying a visible diagnostics preview no longer discards the report being refreshed.
- Shortcut search explains when nothing matches and returns keyboard focus after clearing.
- Test channel only. No native clipboard, physical handset or production relay acceptance.

## [0.28.0-rc.23]

Search and desktop interaction fixes

- Android Workbench ignores leading and trailing full-width or nonbreaking spaces in pasted searches. Matching inside words and titles is unchanged.
- Desktop search and name inputs wait for the input method to commit text. Empty tooltips no longer interfere with Escape or refer to missing descriptions.
- Projects explains when all entries are hidden and can show them without changing which projects are hidden.
- Test channel only. No physical handset, OS input-method or production relay acceptance.

## [0.28.0-rc.22]

Desktop workspace and settings fixes

- Fix a shared-session refresh failure when the desktop has valid archived OpenCode sessions alongside Claude history. Pairing and archive settings are unchanged.
- Startup warnings now check the launch configuration selected for the current project. A broken configuration elsewhere no longer triggers a warning in a project with a usable selection.
- Clearing session search keeps the keyboard focus in the field. Historical version search accepts the full tag displayed in the list, including its v prefix.
- Bursts of notifications no longer discard the one you are reading or using while another can be removed. The Chinese project-loading notice clarifies that some projects are still available.
- Desktop startup availability checks classify the open tabs once instead of scanning the list for each tool.
- Test channel only. No physical handset, production relay or native historical installation acceptance.

## [0.28.0-rc.21]

Project and history fixes

- Android keeps project results and pending reads when you reselect the current computer. If a history request finishes after access or the session list changes, the dialog explains how to retry instead of staying on Loading.
- Android Workbench and desktop Projects avoid repeated search and grouping work without changing matching or sort order. Desktop project resources share overlapping refreshes for the same source.
- Test channel only. No physical handset or production relay acceptance.

## [0.28.0-rc.20]

Workbench and desktop interaction fixes

- Android keeps the scroll position stable when a refresh and a newer filter change overlap.
- The desktop quick menu and advanced form agree on the next enabled tool. Menus keep focus on the destination after an action.
- Composing text in a project or session rename no longer submits an unfinished name or dismisses the editor.
- Test channel only. No physical handset, operating-system IME or production relay acceptance.

## [0.28.0-rc.19]

Workbench and pairing improvements

- Android avoids redrawing an unchanged shared session list and explains terminal draft limits before you send.
- The browser terminal links to pairing and explains when to reload before retrying. Browser-native controls now use the active light or dark palette.
- Test channel only. No physical handset, production relay or end-to-end speed claim.

## [0.28.0-rc.18]

Workbench and remote connection fixes

- Android restores project reads on returning to the app, returns to the previous tab from Settings, and offers code entry when camera permission is denied.
- Windows tracks verifiable Claude resumes started by explicit ID and allows a brief wait for a busy history reader.
- Standalone browser pages follow system appearance, and terminal input waits for a fresh frame after reconnecting.
- Test channel only. Use matching Windows and Android builds. Physical handset and production relay acceptance were not performed.

## [0.28.0-rc.17]

Faster shared sessions

- Windows avoids decoding the same workspace settings repeatedly while checking access to the shared session list. It still verifies the current file on each check.
- Android can display a verified ordinary session list without waiting for its next local polling tick. Pairing, permissions and the archive and management flows are unchanged.
- Test channel only. Use matching Windows and Android builds. Phone end-to-end speed and the production relay were not validated.

## [0.28.0-rc.16]

Workbench refresh

- Pull down from the top of the Android workbench to refresh the selected computers.
- A temporary gap in the relay route no longer appears as an empty list or blocks refresh for a minute. Windows wakes its catalogue scan after a successful native launch.
- Test channel only. Update Windows and Android together. Physical handset and production relay were not validated.

## [0.28.0-rc.15]

Mobile workbench

- Grant a paired Android device full CC Desk access in one explicit desktop confirmation. Existing read-only pairings require an explicit upgrade. You can still revoke access from the desktop.
- Browse projects and session history, start sessions, reconnect to the original terminal, and manage eligible sessions. Supports light, dark and system appearance.
- If a simplified conversation page is unavailable, return to the original terminal. Use that terminal for native CLI input and approvals; a separate mobile approval card is not included.
- Test channel only. Update desktop and Android together. Initial physical-device enrollment and production-relay operation were not validated.

## [0.28.0-rc.14]

Remote session list hotfix

- Fixed verified Codex sessions without an immediately readable title blocking the whole shared list. This covers compressed history and an unreadable optional title index.
- Pairing and permissions are unchanged. Use matching desktop and Android test builds. Physical-phone and production-relay acceptance remain unverified.

## [0.28.0-rc.13]

Remote session list

- Fixed valid long Codex and Claude sessions and clipped OpenCode titles blocking the desktop from publishing the shared list. Android retries while the desktop is preparing it.
- Use matching desktop and Android test builds. Pairing and sharing permissions are unchanged. Physical-phone and production-relay acceptance are unverified.

## [0.28.0-rc.12]

Remote session list

- Ordinary mobile refresh reads the desktop's published session list instead of scanning history on demand. The desktop refreshes it in the background. A first-time load distinguishes preparing from an empty session list.
- Pairing and permissions are unchanged. Use matching desktop and Android test builds. No physical-phone or production-relay acceptance was performed.

## [0.28.0-rc.11]

Remote session list

- Fixed a premature disconnect when a desktop takes more than five seconds to read the shared session list. Pairing and permissions are unchanged. Use matching desktop and Android builds.
- Isolated transport regression passed. No physical-phone or production-relay acceptance.

## [0.28.0-rc.10]

Remote connections

- Remember the verified relay address after restarting the desktop app. This does not reopen access or change a phone’s permissions.
- Share the ordinary catalogue without choosing sessions. Live terminal sharing has a separate control and authorization. Android shows saved computers first, with aliases and desktop setup in the device menu.
- Android no longer asks for confirmation while automatically refreshing the list. It waits for a fresh signed offer when an old one is about to retire, without resending an action.
- Shared desktop dialogs avoid repeated style reads while opening and navigating. System confirmation and permissions are unchanged.

Test scope

- Includes the Antigravity CLI and optional RustDesk handoff from RC9. RustDesk handles whole-desktop access independently and is not embedded.
- Test channel only. Use the matching desktop and signed Android builds. No physical-device or production-relay acceptance was performed.

## [0.28.0-rc.9]

Whole-desktop remote access
- Windows Remote Connections settings guide the optional self-hosted RustDesk setup. Android can open its verified official RustDesk app from a paired computer’s device card. Both devices need RustDesk; screen and keyboard control are not embedded in CC Desk.
- RustDesk grants and revokes desktop access independently. Removing a shortcut or revoking CC Desk pairing does not revoke RustDesk access. CC Desk never stores the desktop access password.

Antigravity CLI
- Default off. Enable Antigravity in CLI settings to start a new conversation, resume by ID, or continue the latest conversation in the current workspace. If there is no resumable conversation, AGY may open a new one.
- Existing CC Desk session authorization is unchanged; AGY’s private history is not imported into the remote catalogue.

Test scope
- Windows, macOS, Linux and signed Android ARM64 are shipped together in the test channel. Stable and the production CC Desk relay are unchanged.
- No physical phone/Windows unattended-control, reconnect, or revocation acceptance was performed; authenticated AGY session restoration was not exercised.

## [0.28.0-rc.8]

Remote Connections

- Pair by QR or code. The QR camera preview preserves proportions. Reopen the app to see verified paired computers even offline, and set local aliases on either side.
- Pair and share unarchived sessions in one desktop approval, or pair without sharing. The ordinary list includes eligible open and closed sessions across local projects without choosing a project, CLI or session.
- A connection interruption does not restore revoked access. Stop immediately withdraws local sharing; an interrupted relay cleanup can be retried without reopening access.

Scope

- Session management and terminal control still require separate, device-specific authorization. The ordinary catalogue is read-only. No remote permanent deletion.
- Test channel only. Use the Windows installer and signed Android APK from this same release. Physical Android enrollment and in-place upgrade have not been validated in the available environment. Production relay and Stable are unchanged.

## [0.28.0-rc.7]

Added

- The Windows Remote Connections settings can grant one paired Android phone up to five minutes of CC Desk session management. No project or CLI picker is required.
- Manage eligible Desk-owned Codex, Claude Code and OpenCode sessions across visible local projects. The ordinary list includes open and closed sessions; the separate Archives view lets you restore an archived session.
- Rename, archive, restore or close eligible sessions. Reconnect to the active original session to see its live output without restarting it.

Limits

- Test-channel only. Update both the Windows desktop and Android app. The production relay and Stable channel are unchanged.
- Management reconnect is read-only; terminal input still requires separate authorization. No permanent deletion or automatic replay of uncertain writes.
- Tested with isolated native sessions and relay traffic. Physical handset use and the production relay were not validated.

## [0.28.0-rc.6]

Fixed

- Android waits for the pairing cancellation result. If the computer was already saved, it remains visible as paired.

Improved

- The Android app separates paired computers and shared sessions into tabs. See saved computers offline, edit their local names, and search sessions loaded from a single computer or all paired computers. When some results have not loaded, the app says so.
- Pair by QR code or pairing code. The manual form keeps field labels visible, focuses invalid input, and scrolls on short screens. An approved pairing can resume local recovery after an interruption.
- Keep your place while reading terminal output. Use Latest output to jump back intentionally; stop and common keys stay reachable. Input with uncertain delivery is not automatically resent.

Limits

- Test-channel prerelease. Stable Latest and the production Relay are unchanged. Only explicitly shared sessions are listed; full device-wide catalogue and lifecycle management are not included. Existing approved session control retains the same permissions.
- The production relay route and new physical-device enrollment have not been verified end to end.

## [0.28.0-rc.5]

Improved

- The Android app separates paired computers and shared sessions into tabs. See saved computers offline, edit their local names, and search sessions loaded from a single computer or all paired computers. When some results have not loaded, the app says so.
- Pair by QR code or pairing code. The manual form keeps field labels visible, focuses invalid input, and scrolls on short screens. An approved pairing can resume local recovery after an interruption.
- Keep your place while reading terminal output. Use Latest output to jump back intentionally; stop and common keys stay reachable. Input with uncertain delivery is not automatically resent.

Limits

- Test-channel prerelease. Stable Latest and the production Relay are unchanged. Only explicitly shared sessions are listed; full device-wide catalogue and lifecycle management are not included. Existing approved session control retains the same permissions.
- The production relay route and new physical-device enrollment have not been verified end to end.

## [0.28.0-rc.4]

Added

- The Windows desktop app has a dedicated Remote Connections view for first-time setup, Android pairing, and sharing or stopping an explicitly selected CC Desk session.
- The native Android app pairs by QR code or pairing code, lists shared sessions across paired computers, and provides live output, single-line input, and common terminal keys.
- Read-only viewing and desktop-approved control are separate. Control is limited to the selected device and session and ends on expiry or revocation. Input with uncertain delivery is not automatically resent.

Important

- This is a test-channel prerelease. Stable Latest and the production relay are unchanged. It is not a general-purpose remote desktop or device administration tool; multi-line paste is not enabled.
- Physical Android enrollment and the production relay route have not been verified end to end.

## [0.28.0-rc.3]

Changed

- Standard Windows, macOS and Linux packages are desktop-only and exclude the remote Host and browser runtime assets. Experimental remote access remains separate.
- Release validation installs the exact updater-signed Windows NSIS package on a disposable hosted runner, checks bundled ConPTY, and uninstalls it before upload. Updater signatures are not Windows Authenticode.

Important

- This is a Test-channel prerelease. Stable Latest remains unchanged. This does not certify real CLI sessions, mobile remote access, or authenticated Antigravity restore.

## [0.28.0-rc.2]

Added

- The standard Windows package includes the remote Host and both browser runtimes. Remote access is Locked by default and requires explicit setup and authorization.
- Activity Diagnostics can be enabled for session and history operations. Capture is off by default.

Fixed

- Recognize supported RGB colors and cursor styles in terminal output.

Important

- Validated a synthetic Codex session in the ordinary Windows desktop executable: one rename persisted after refresh and reopening the same session from history after a fresh app launch. An independent official Codex CLI 0.169.1 process read back the same session ID and new name.
- This does not validate a signed RC2 installer, public Relay or phone enrollment, or full authenticated native-terminal workflows. Antigravity remains off by default; authenticated restore has not been verified.
- This is a Test-channel prerelease; Stable Latest remains unchanged.

## [0.28.0-rc.1]

Added

- Opt-in Antigravity CLI profiles with explicit new-session, conversation-ID and continue actions. Antigravity remains disabled by default.
- A separate local remote-trial build profile with explicit Host approval, cancellation, bounded waiting/reconnect and lease maintenance for trials of at most 60 seconds.

Important

- This is RC preparation, not a publication. The standard release installers do not include the remote-host feature and both browser runtimes; remote trials require the separate local build profile. This is not long-term unattended access or cross-App recovery.
- Real phone enrollment, browser-trusted TLS, ordinary installed desktop behavior and authenticated Antigravity session restore remain unverified. Isolated browser tests use synthetic origins and public virtual credentials.
- Antigravity can access the OS keyring on launch. A temporary HOME does not isolate credentials; historical smoke tests do not prove credential isolation or a credential leak. Use a separately authorized isolated identity for authentication testing.
- Stable Latest remains unchanged. Publication still requires the protected-main CI, coverage and signed platform gates. Native All, real installation/return and live-user certification remain separate.

## [0.27.0]

Added

- Choose Stable, Test or Preview updates, with bounded cancellation, candidate validation, release history, manual recovery guidance and local redacted diagnostics. Stable remains the default; changing channels does not silently downgrade.
- Archive eligible Windows Codex conversations through the official metadata API and permanently delete eligible archived roots individually or in batches.

Improved

- Reduce repeated history scans and list sorting, return verified archive feedback sooner, and keep healthy Claude conversations visible when an unrelated transcript is damaged.
- Handle verified Windows project-path aliases and compressed Codex histories, preserve native Codex paste handling, and display saved Claude names after long metadata prefixes.

Important

- Permanent deletion is irreversible and starts directly from the delete action without an extra confirmation dialog. Eligibility, fresh-source, activity and uncertain-result checks remain in place. Batches are not atomic; cancellation stops only unsent items.
- Native archive and permanent deletion remain limited to supported Windows Codex sources. Existing Claude recovery records and OpenCode native archives retain restore support; new recovery/archive panels and Claude/OpenCode permanent deletion are not offered. No data is migrated or deleted automatically.
- Archive success verifies the selected root, not complete descendant or external-writer behavior. Unknown write results are reconciled read-only, never blindly replayed. Back up important data.
- Live user sessions, installed Windows WebView2 acceptance, original native All, D20 and signed installation/return remain separately unverified. Performance fixtures are not live latency guarantees. Updater signatures are not Windows Authenticode.
- Antigravity and remote/mobile capabilities are not included in this release.

## [0.27.0-rc.12]

Improved

- Speed up archiving displayed Codex sessions by avoiding repeated scans of unrelated histories while retaining fresh target and source checks.
- Keep unchanged project groups and their sorted session lists stable during updates.
- Execute eligible archived-session deletion from the delete action without an extra confirmation dialog.

Important

- This is a prerelease. Stable Latest remains unchanged. Permanent deletion is irreversible; eligibility checks and uncertain-result reconciliation remain in place.
- Performance measurements use isolated synthetic histories, not Codex Desktop latency guarantees. Live user sessions, installed WebView2, native All, D20 and signed installation/return remain separately unverified. Updater signatures are not Windows Authenticode.

## [0.27.0-rc.11]

Fixed

- Fix Codex archive being rejected as an ambiguous source when Windows stores two verified spellings of the same project path. This also covers compressed conversation histories.
- Keep genuine cross-project, changed-source and uncertain-operation checks without adding another archive confirmation.

Important

- This is a prerelease. Stable Latest remains unchanged. No automatic migration, archive, restore or deletion is performed.
- Verification used isolated Codex 0.169.0 histories. Live user sessions, installed WebView2 acceptance, native All, D20 and signed installation/return remain separately unverified. Updater signatures are not Windows Authenticode.

## [0.27.0-rc.10]

Fixed

- Keep healthy Claude conversations visible when another transcript contains malformed JSON or invalid text during extended title lookup. Retain the affected conversation's last proven list entry and report its read failure.
- Preserve rejection of conflicting session identities, changed files and revoked source access.

Important

- This is a prerelease. Stable Latest remains unchanged. No automatic migration, archive, restore or deletion is performed.
- Validation used isolated transcript fixtures. Live model sessions, installed WebView2 acceptance, native All, D20 and signed installation/return remain separately unverified. Updater signatures are not Windows Authenticode.

## [0.27.0-rc.9]

Fixed

- Allow an unrelated Codex session that is still identifying itself to remain open while you archive a closed conversation. Target and child-session conflicts still stop the operation.
- Fix Windows build preparation when the PowerShell Archive module is incompatible with its runtime.

Important

- This is a prerelease. Stable Latest remains unchanged. No automatic migration, archive, restore or deletion is performed.
- Unknown operation results still require reconciliation, and permanent deletion still requires confirmation. Ordinary archive does not add an extra confirmation dialog.
- Target and child-session writer conflicts were checked in isolated Codex 0.169.0 sessions. Other CLI versions, live user sessions, native All, D20 and signed installation/return remain separately unverified. Updater signatures are not Windows Authenticode.

## [0.27.0-rc.8]

Fixed

- Show the saved Claude conversation name after long metadata prefixes, and report a list-sync failure instead of silently keeping an old title.

Improved

- Reduce repeated Windows directory traversal during Codex history scans and archive preparation while keeping fresh file reads and source checks.

Important

- This is a prerelease. Stable Latest remains unchanged. No automatic migration, restore or deletion is performed.
- Archive, restore and permanent-delete safeguards remain unchanged. Claude and OpenCode permanent deletion is still unavailable.
- Performance measurements used isolated synthetic histories and do not guarantee a fixed duration for real sessions. Live model sessions, installed application acceptance, native All, D20 and signed installation/return remain separately unverified. Updater signatures are not Windows Authenticode.

## [0.27.0-rc.7]

Fixed

- Show archive completion once the exact native root has been verified, while the session list continues refreshing in the background. Keep genuine history-read warnings visible and uncertain writes behind read-only verification.
- Combine repeated history refreshes and unknown-archive checks to avoid redundant scans, especially with many sessions or projects.

Improved

- Remove the separate Claude recovery and OpenCode native-archive panels from the archive drawer. Existing Claude recovery records remain available inline for safe restore, and already natively archived OpenCode rows retain their individual restore action.

Important

- This is a prerelease. Stable Latest remains unchanged. No automatic data migration, restore or deletion is performed. Back up important data.
- Normal Desk archive/restore and Codex native archive/permanent-delete safeguards remain unchanged. Claude and OpenCode permanent deletion is still unavailable; new Claude recovery removals and OpenCode native archives are no longer offered by the UI.
- Codex archive success verifies the selected root, not all descendants or external writers. Existing recovery and native restore still require a supported, verified Windows source; unknown outcomes are reconciled read-only and are not automatically retried.
- Isolated tests do not certify live model sessions, the installed application, native All, D20 or signed installation/return. Updater signatures are not Windows Authenticode.

## [0.27.0-rc.6]

Added

- A separate Claude recovery area on Windows: move the verified main transcript to a persistent recovery location and restore it without overwriting another file.
- Reversible OpenCode native archive and restore on Windows through a separate panel. Restoring native state does not start a terminal or automatically remove the Desk archive marker.

Fixed

- Allow Codex archiving with verified unrelated structured sessions open, while blocking related sessions, unknown activity and conflicting maintenance.
- Accept canonical Windows history paths during rename and keep metadata-operation ownership until helper cleanup finishes.

Important

- This is a prerelease. Stable Latest remains unchanged. Claude and OpenCode permanent deletion is not implemented and remains disabled; these recovery and archive features are not permanent deletion. Existing Codex deletion remains a separate Windows-only operation with its own review and confirmations.
- Claude recovery moves only the main transcript, leaving children, attachments and native indexes in place. OpenCode archive preserves records and requires Node.js 24.18 or newer and a supported local database schema. Unknown sources or outcomes are refused or reconciled read-only, never automatically retried.
- These operations require eligible closed, Desk-archived records and verified local sources. Claude recovery and OpenCode archive require a supported Windows/NTFS source and idle CC Desk runtimes; the Codex concurrency exception does not apply to them. Existing Desk markers are not migrated automatically. Back up important data.
- Isolated Windows WebView checks cover the production controls and authenticated IPC; the OpenCode path runs the official metadata helper against synthetic data. They do not certify an installed application, real model sessions, complete descendants or external writers. D20/native All and signed installation/return remain unverified. Updater signatures are not Windows Authenticode.

## [0.27.0-rc.5]

Fixed

- Allow Windows Codex native archiving while unrelated structured Claude, OpenCode or Legacy sessions are open. Keep Codex, raw, unknown and maintenance activity blocking unsafe writes.
- Return archive feedback without a redundant full history scan and shorten cleanup after the official metadata operation completes.

Improved

- Archive closed or stopped sessions with one click. Running sessions still require stop-and-archive confirmation, and permanent deletion keeps its separate preview and confirmations.

Important

- This is a prerelease. Stable Latest remains unchanged. Native archiving is Windows Codex only; Claude and OpenCode retain Desk-only hiding. Existing Desk-only archives require restoring the display marker before explicit native archive.
- Native archive may affect child sessions, stop active descendants and involve other projects. Success verifies the root only; descendant completion remains unverified. Uncertain writes are reconciled read-only and are not automatically replayed.
- Synthetic checks do not certify real Codex archive/delete, installed Windows WebView2, complete descendants or external writers. D20/native All and signed installation/return remain unverified. Updater signatures are not Windows Authenticode.

## [0.27.0-rc.4]

Fixed

- Connect Windows Codex Native archive to the official metadata API instead of only hiding the session in CC Desk. Verify the archived root and refresh already loaded projects from the same source.
- Keep uncertain archive results behind read-only reconciliation rather than retrying the write. Preserve exact source, profile, session and activity checks.

Important

- This is a prerelease. Stable Latest remains unchanged. Native archiving is currently Windows Codex only; Claude and OpenCode keep their existing Desk-only hide behavior, and native archiving on Unix is unavailable.
- Existing Desk-only archives are not migrated automatically. Restore their Desk display marker first, then explicitly choose Native archive. Permanent deletion still requires a natively archived eligible root and its separate preview and confirmations.
- The official archive operation may affect the native child-session tree, stop active descendants and affect other projects. A successful receipt verifies only the root; descendant completion remains unverified.
- Isolated synthetic metadata-server checks do not certify real Codex CLI archive/delete, installed Windows WebView2, complete descendants or external-writer cases. D20/native All and signed installation/return roundtrips remain unverified. Updater signatures do not certify those behaviors or Windows Authenticode.

## [0.27.0-rc.3]

Improved

- Open permanent-delete review from a separate icon at the end of each archived session row. Remove the permanent-delete module below the list and keep existing deletion receipts available from the drawer's result icon.

Fixed

- Allow known natively archived Codex sessions with bounded history metadata or shortened titles to reach read-only deletion preview. Show specific reasons when activity, missing sources, read failures or Desk-only archiving block review.

Important

- This is a prerelease. Stable Latest remains unchanged. Permanent deletion is still limited to eligible archived Codex roots on Windows; Claude, OpenCode and Unix remain unavailable.
- Permanent deletion cannot be undone. Review still requires two separate confirmations and both risk acknowledgements. The selected native root and its execution-time subtree are the scope; the preview is not a complete frozen descendant list. Existing source, activity, expiry and one-shot execution checks remain in force.
- These interface changes were checked with synthetic history and a browser bridge. Real Codex CLI deletion, installed Windows WebView2, full descendant and external-writer cases, D20/native All and signed upgrade/return roundtrips remain unverified. Updater signatures do not certify those behaviors or Windows Authenticode.

## [0.27.0-rc.2]

Added

- Select multiple eligible archived Codex sessions on Windows, filter by name, CLI or project, and review one batch before two separate confirmations. Selected roots run in sequence without another confirmation for each item.

Fixed

- Keep previews for other roots valid after one root in the same history source is deleted. Recheck the selected root's source, original files and configuration before dispatch.
- Stop unsent items on cancellation, expired previews, changed sources, blocked results or uncertain outcomes. Preserve per-item receipts and refresh each acknowledged original source once.

Important

- This is a prerelease. Stable Latest remains unchanged. Claude, OpenCode and Unix permanent deletion remain unavailable.
- Permanent deletion cannot be undone. A batch is not atomic and does not roll back completed items. A selected root includes its native subtree at execution time; the preview is not a complete frozen descendant list. Previews expire after 120 seconds, so large or delayed batches may need a smaller new selection and fresh confirmations.
- Batch behavior was checked with synthetic files, subprocesses and a browser bridge. Real Codex CLI batch deletion, installed Windows WebView2, full descendant and external-writer cases, D20/native All and signed upgrade/return roundtrips remain unverified. Updater signatures do not certify those behaviors or Windows Authenticode.

## [0.27.0-rc.1]

Added

- Choose Stable, Test or Preview updates. Stable remains the default; returning to Stable never silently downgrades. Updates show their current stage, support bounded cancellation, and reject stale or untrusted candidates.
- Browse historical release information and manual recovery guidance. Ignore one exact candidate without hiding later versions, and review local update history or retry a failed check.
- Copy local redacted diagnostics, including bounded version probes for the selected CLI profile. Nothing is uploaded automatically.
- Permanently delete eligible archived Codex roots on Windows with a preview, two separate confirmations and explicit irreversible-risk warnings. The native root and its execution-time subtree are the scope; the preview does not claim a complete frozen descendant list. Active or unproven sources are refused. Unknown outcomes are checked before any retry.

Fixed

- Restore native Ctrl+V and paste handling in structured Windows Codex sessions without forwarding clipboard text or replaying uncertain input.
- Validate compressed Codex history when the native API reports a missing logical .jsonl path, while preserving source and session identity. Metadata rename requests explicit login and makes no model call.
- Keep invalidated delete previews queryable before dispatch. Refresh the original source after a delete is acknowledged, including through read-only reconciliation after switching targets, and preserve unrelated history rows.

Important

- This is a prerelease. Stable Latest remains unchanged. Claude and OpenCode permanent deletion remain disabled because their source or writer protection is not yet sufficient.
- Isolated product-backend deletion of one synthetic original was verified with Codex 0.167. The permanent-delete document IPC and visible WebView path remain unverified after a blocked test-instance lifecycle. Full descendants and partial failures, Unix, installed application behavior, D20/native All, real AI naming and signed upgrade/return roundtrips remain unverified. These limits are not certified by updater signatures; Windows Authenticode is also separate.

## [0.26.0]

Fixed

- Retain pending Codex identity until an authenticated first event arrives, and preserve exact-ID title/history refresh when a later event reports a previous identity. Never merge sessions by matching titles or timestamps.
- Accept one leading UTF-8 BOM at the Codex Hook reporter input boundary after the original raw 64 KiB limit. Preserve JSON/metadata validation, authentication and privacy filtering.
- Adapt supported Windows Codex launch routes and terminal capability, and retain the OpenCode observer without an auxiliary version probe.
- Read migrated OpenCode v2 history with nullable titles through the selected CLI database source. Create and rename supported sessions through authenticated official metadata APIs with exact readback, and refresh eligible history after database/WAL changes while respecting pure mode.

Important

- This stable release promotes the RC1-RC3 fixes to Latest and the stable updater as 0.26.0. The separately developed 0.27 update/recovery features and remote/mobile work are not included.
- Windows Hook regression uses synthetic events through the actual PowerShell wrapper, production reporter and authenticated local intake. The observed BOM prefix is supplied in the synthetic input on this development host; hosted test subprocesses use system PowerShell Modules only.
- Full installed Windows WebView, the original live duplicate-row case, account-backed model turns, D20 Layer-C, original unfiltered native All and real AI automatic naming remain unverified. Updater signatures do not certify Windows Authenticode or real installation/return acceptance. No universal duplicate-row fix or future CLI compatibility is claimed.

## [0.26.0-rc.3]

Fixed

- Accept one leading UTF-8 BOM in Codex Hook reporter input, including the prefix observed in a Windows PowerShell transport. Keep the original raw 64 KiB input limit, JSON and metadata validation, authentication and privacy filtering.

Important

- This is a prerelease test package. Download it explicitly; stable Latest and the stable updater channel remain unchanged.
- Regression checks exercise the production reporter, actual Windows PowerShell wrapper and authenticated local intake for SessionStart, UserPromptSubmit and Stop, including space, Chinese and apostrophe paths plus direct launch. This development host does not add a BOM itself; the observed prefix is supplied in synthetic input through the real chain.
- No real user conversation, model call or installed application restart is used. The reported live duplicate-row case, full installed Windows WebView, D20 Layer-C, original unfiltered native All and real AI automatic naming remain unverified. This correction does not certify every cause of duplicate rows.

## [0.26.0-rc.2]

Fixed

- Keep Codex title and history refresh active when an authenticated turn event reports a previous session ID, while retaining the current exact identity.
- Read migrated OpenCode v2 session history, including unnamed sessions, and resolve the selected CLI's database path without silently showing an old channel database.
- Create and rename supported OpenCode v2 sessions through the authenticated official metadata API. Accept an initially absent title and require exact title readback after a single rename request.
- Refresh OpenCode v2 history after database or WAL changes for an eligible owned resumed session. Treat these changes only as refresh cues; optional observation remains disabled in pure mode.

Important

- This is a prerelease test package. Download it explicitly; the stable Latest release and stable updater channel remain unchanged.
- OpenCode 2.2.5 metadata checks use isolated local roots without paid model calls. Database refresh cues do not certify live activity badges or account-backed model turns. Full installed Windows WebView, D20 Layer-C and real AI automatic naming remain unverified.
- The earlier field report of two rows with distinct native IDs is not fully certified fixed. Session identity remains exact; titles and timestamps never merge different sessions. Unsupported or future CLI contracts may lose optional enhancements.

## [0.26.0-rc.1]

Preview release

- Keep Codex identity pending until an authenticated event arrives, so a delayed first event does not falsely report that session linking is unavailable. Preserve exact-ID titles and history projection during refresh and close; restored runs still need a new authenticated event.
- Adapt the supported Windows Codex npm and canonical native launch routes by their same-run structure and authenticated events instead of a CLI version string. Observe OpenCode in the selected run without a version probe; retry at most twice after transient loopback transport failures using the same authenticated event ID.
- Declare the interactive PTY's terminal capability to avoid an inherited TERM=dumb warning. Keep Claude Code behavior unchanged.

Important

- This is a prerelease test package. It does not become the stable Latest release or an automatic stable update.
- The earlier field report of two rows with different native IDs is not root-caused or certified fixed. Never merge sessions by matching title or time. A diagnostic build completed one new-session title, refresh, close and restore sequence; the restored run's identity event, full installed-app flow and real AI automatic naming remain unverified.
- Arbitrary custom wrappers, legacy native layouts, Unix identity enhancement and future incompatible CLI protocols are not newly certified. An unsupported identity capability remains visible rather than silently inventing an association.

## [0.25.2]

Fixed

- Refresh Codex history titles after an idle transition, including delayed naming when no Stop hook arrives.
- Preserve readable names when a Codex title index has a partially appended record or exceeds the normal read limit; retain already observed same-source titles during incomplete close-time reads.

Important

- Identity hooks and supported launcher requirements remain unchanged. Sessions missing startup identity still require a supported launch or resume.
- Cold reads cannot recover older names outside the bounded large-index tail, or names saved only in Codex SQLite after index persistence fails. Title writes beyond the bounded retry window require another refresh cue.
- The reported field trigger, complete installed-app behavior and real AI automatic naming have not been certified.

## [0.25.1]

Fixed

- Restore authenticated session identity for the audited official Windows npm Codex CLI 0.164.0 wrapper, allowing newly started sessions to follow CLI history titles and fold their exact history entry.

Important

- Start a new Codex session after updating. Existing sessions launched without identity hooks cannot acquire them by refreshing the list.
- Identity synchronization requires the supported direct-path npm 0.163.0 or 0.164.0 wrapper, enabled CLI hooks, and NODE_OPTIONS unset or empty. Native-executable and custom-launcher admission remains unchanged.
- Complete installed-app behavior and real AI automatic naming have not been certified for this patch.

## [0.25.0]

Added

- Toggle the session list with Ctrl+B on Windows/Linux or Cmd+B on macOS. Terminal input, editing fields and existing shortcut bindings keep priority.

Improved

- Update the Vue interface and native Tauri/TLS dependencies while preserving compact controls, saved settings and application permission boundaries.
- Strengthen automated regression checks and optional CI timing measurement without reducing the required test inventory.

Important

- Existing CLI model/provider settings and native session ownership remain unchanged. Optional CLI enhancements still depend on supported official interfaces.
- Account-backed model turns, D20 Layer-C, original native All and installed Windows WebView acceptance have not been certified for this source. Some Rust dependency advisories remain under review; no universal security or compatibility certification is claimed.

## [0.24.0]

Added

- Use OpenCode alongside Claude Code and Codex CLI for native new sessions, exact-session resume, project preferences and local history, while keeping CLI model and provider settings in the original tools.

Fixed

- Start fresh settings with only Claude Code enabled and retain saved tool preferences. Keep compact icon-only switches and apply OpenCode history visibility immediately without stopping open terminals.
- Rename eligible OpenCode conversations through the official metadata API, verify the persisted title and hide unavailable rename actions. Show supported activity through the shared session badges, retaining distinct idle, working, permission, question, error and unknown states.
- Read OpenCode SQLite history coherently with WAL/SHM and honor safely scoped custom databases. Reject incomplete or invalid sources without silently losing older history or replaying an uncertain session-creation request.
- Keep newer Claude SessionStart identities when delayed Stop events arrive. Retain Codex title synchronization, exact history deduplication, active-session filtering and session-list keyboard focus fixes.

Important

- This is the stable 0.24.0 release. Installation remains your choice when an update is offered.
- Saving an OpenCode profile updates the workspace document. Older CC Desk versions can reject that document with WORKSPACE_INVALID; historical-version switching does not roll back shared CLI settings, history or project files.
- Optional OpenCode activity observation uses the examined official CLI 1.19.0 contract. Unrecognized versions skip it without making it a launch requirement; compatibility with every future CLI is not guaranteed.
- Account-backed model turns, D20 Layer-C, original native All and installed Windows WebView acceptance have not been certified for this source. Existing dependency advisories are unchanged by this release preparation.

## [0.24.0-rc.4]

Fixed

- Start fresh settings with only Claude Code enabled, while preserving every saved tool preference. Restore compact icon-only tool switches with reliable enabled/disabled brightness.
- Apply OpenCode support changes to session history immediately, without refreshing or stopping open terminals.
- Rename eligible OpenCode conversations through the official metadata API and retain their titles after restart. Hide rename actions when the source cannot be safely verified.
- Show OpenCode activity through the shared session badges, distinguishing working, idle, permissions, questions, errors and unknown state. Preserve identity and status across delayed events and clean up disposed observers.

Important

- This is a prerelease test package; the stable updater channel remains unchanged.
- Optional OpenCode activity observation is enabled only for the examined official CLI 1.19.0 contract. Unrecognized versions skip this enhancement without adding a launch requirement; compatibility with every future CLI is not guaranteed.
- Isolated official CLI metadata/plugin checks did not call a paid model. Account-backed model turns and installed Windows WebView acceptance have not been certified for this source.

## [0.24.0-rc.3]

Unpublished candidate

- This candidate was not released because its main CI did not pass. Its provider settings and OpenCode fixes continue in 0.24.0-rc.4.

## [0.24.0-rc.2]

Test release

- Add OpenCode as a third native CLI with owned terminal launches, exact-ID resume and project-scoped SQLite history.
- Improve Claude Code session identity after delayed hooks, Codex command-wrapper compatibility, active session filtering and focused keyboard shortcuts.
- Keep optional OpenCode session preparation and history safe when the CLI, database schema or capability probe is unavailable.

Important

- This is a prerelease test package. Download and run it explicitly; the stable updater channel remains on the latest stable release.
- OpenCode integration was checked against official CLI 1.19.0 without paid model calls. Account-backed create/resume and installed Windows WebView acceptance remain separate checks. Older or future CLI versions may lose optional history or title features while basic terminal launch remains available.

## [0.23.5]

Fixed

- Restore new and resumed Codex sessions launched through Windows npm command wrappers.
- Keep automatic Codex titles and a single history entry when using the supported official npm wrapper.
- Apply launch-configuration changes without restarting CC Desk.

Important

- Codex title synchronization supports the official npm 0.163.0 wrapper at its direct path, with NODE_OPTIONS unset or empty. Other wrappers or Node options can still launch, but title synchronization and history deduplication may be unavailable.
- Historical-version rollback failures remain under investigation.

## [0.23.4]

Added

- Quiet background update checks, with a notification in Settings when an update is available. You still choose when to install.

Improved

- New configurations start with Claude Code and its activity updates enabled. Existing CLI and observation preferences are preserved.

Fixed

- Restore Claude session activity updates and show Rename only for conversations that can be renamed.
- Show Codex automatic conversation titles and keep one session entry after refreshing.
- Keep dismissed history warnings consistent across the session list, notices and details.
- Let F2 follow session-list focus, leaving terminal function keys to the CLI.

Important

- Claude GUI rename requires Node.js 22.13 or newer on the launch configuration's PATH and readable local history. Codex title updates require compatible CLI support and may be unavailable when CLI hooks are disabled.
- Historical-version switching supports the approved Windows releases. Shared CLI settings, conversation history and project files are not rolled back; back up important data before switching.

## [0.23.3]

Fixed

- Keep the terminal's last row visible when resizing the window or changing fonts.
- Improve history refresh and recovery notices, and restore rename availability for readable conversations.
- Use the CC Desk application icon in the Windows installer.

Important

- Unreadable or damaged history sources can still leave the list incomplete. Resolve the file-access problem, then retry the affected source.
- Historical-version switching does not roll back shared CLI settings, conversation history or project files; back up important data before switching.
