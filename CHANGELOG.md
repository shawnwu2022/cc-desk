# Changelog

## [Unreleased]

## [0.28.0-rc.26] - 2026-12-02

### Fixed

- Retry deferred local pairing verification when the saved device list becomes readable again.
- Report unsuccessful manual pairing rechecks and preserve the existing pairing.
- Keep the lifecycle filter during Android activity recreation without persisting search or session data.
- Preserve the current history page on a temporary pagination failure and prioritize the selected desktop during initial catalogue loading.
- Reread the selected desktop catalogue after a session action is refused before dispatch, without replaying the action.

### Validation scope

- Test candidate. Physical handset reconnect, opening history and live state synchronization remain unverified.


## [0.28.0-rc.25] - 2026-12-02

### Fixed

- Offer a refresh of the current catalogue when a saved history reference no longer opens.
- Explain when a stale rename or close request was not sent; never retarget or replay it.
- Recheck a saved Android device against its original local receipt and existing hardware keys without pairing again.

### Validation scope

- Test candidate. Android API 35 compilation and focused source/JVM regression passed. Physical handset reconnect, session opening and live state synchronization remain unverified.


## [0.28.0-rc.24] - 2026-12-01

### Fixed

- Show loading and failure states when opening Remote Connections in desktop settings.
- Allow copying an existing diagnostics preview without losing the incoming report.
- Explain an empty shortcut search and return keyboard focus after clearing it.

### Validation scope

- Desktop component checks do not prove native clipboard, physical handset or production relay acceptance.


## [0.28.0-rc.23] - 2026-12-01

### Fixed

- Ignore leading and trailing Unicode spaces in Android Workbench search.
- Keep input-method drafts local until the text is committed.
- Keep empty tooltips out of keyboard and accessibility flows.
- Explain when all desktop projects are hidden and offer one-click viewing without changing hidden status.

### Validation scope

- Android API/JVM and desktop component checks do not prove physical handset, OS input-method or production relay acceptance.

## [0.28.0-rc.22] - 2026-12-01

### Fixed

- Prevent valid OpenCode archive markers from aborting the Claude-backed shared session catalogue.
- Scope startup CLI warnings to the current project's selected configuration.
- Preserve keyboard focus when clearing desktop session search.
- Accept the displayed v-prefixed tag in historical version search.
- Avoid replacing an active notification when an inactive one can be evicted.
- Clarify the Chinese partial project-loading notice.

### Improved

- Classify open terminal tabs once per desktop launch-availability projection.

### Validation scope

- Desktop component and isolated regression tests do not establish physical handset, production relay or native historical installation acceptance.

## [0.28.0-rc.21] - 2026-12-01

### Fixed

- Android Projects retains loaded and in-flight results when you select the same verified computer again.
- Android history shows how to retry if verification or the catalogue state changes while reading, without displaying a stale page.

### Improved

- Android Workbench tests a device alias once per desktop fallback search render.
- Desktop Projects normalizes each session path once per grouping pass and skips per-project search when the query is blank.
- Overlapping desktop project-resource refreshes share the in-flight read for the same source and category.

### Validation scope

- Synthetic JVM and frontend operation counts are not end-to-end phone timings. No physical handset or production relay acceptance.

## [0.28.0-rc.20] - 2026-12-01

### Fixed

- Android Workbench ignores stale posted scroll restores after a newer filter change or lifecycle transition.
- The quick session menu and advanced form use the same fallback when the configured tool is disabled.
- Desktop menu actions preserve focus already moved to a destination.
- Project and session rename leave input-method composition keys to the input method.

### Validation scope

- Hosted component tests and isolated Android fixtures are not acceptance on a physical handset, an operating-system input method, or the production relay.
- Claude long history and OpenCode body support are not claimed in this release.

## [0.28.0-rc.19] - 2026-12-01

### Improved

- Android Workbench avoids redrawing an unchanged, verified all-computer ordinary session list. Initial renders and changed inputs still show the full list.
- The Android terminal explains draft limits before sending and does not partially accept a toolbar paste that no longer fits.
- The standalone browser terminal links to device pairing and explains when a reload is needed to retry a profile lookup.
- Both standalone browser pages apply the active palette to browser-native controls.

### Validation scope

- A synthetic JVM fixture counts avoided row renders, not phone latency. Physical handset and production relay acceptance were not performed.
- New diagnostic fixtures characterize long Claude history and the existing generic OpenCode body refusal. They do not claim to fix either reader.

## [0.28.0-rc.18] - 2026-12-01

### Fixed

- Android distinguishes a desktop project catalogue that is still preparing from a failed read, and starts a fresh project read safely after returning to the foreground.
- Android Settings returns to the previous tab. If camera permission is denied, pairing offers manual code entry.
- A verified Windows Claude resume by explicit ID can provide current run status to authorized Workbench clients. Interactive picking and ambiguous older run ownership remain unchanged.
- History requests can wait briefly when a background scan owns the slot. Sharing permissions and file-format support are unchanged.
- The browser terminal shows the current frame before accepting input on reconnect. Both standalone browser pages follow system appearance.
- Desktop project controls toggle correctly, and the project open-session count no longer repeats full session scans.

### Validation scope

- This is a test release, not completion of the full audit. Physical handset and production relay acceptance were not performed. No mobile end-to-end speedup is claimed.

## [0.28.0-rc.17] - 2026-12-01

### Improved

- Verify repeated Windows remote portfolio revisions without decoding unchanged workspace JSON again. Every check still holds the existing lock, reads the current file, and fully validates any changed content.
- Wake Android as soon as the verified ordinary catalogue is available or still preparing. The original polling and state checks remain as fallback.

### Validation scope

- Windows component benchmark uses a synthetic workspace and is not a phone latency measurement. No physical handset or production relay acceptance is claimed.

## [0.28.0-rc.16] - 2026-12-01

### Added

- Refresh the selected computer scope by pulling down from the top of the Android workbench.

### Fixed

- Treat a temporarily missing relay route as a pending catalogue instead of showing an empty list and holding the request open for another minute.
- Wake the Windows background catalogue scan after a successful native launch or a finished mutation. Retry a busy scan slot on a short cadence without changing snapshot authorization.

### Validation scope

- Use matching Windows and Android test builds. No physical handset or production-relay acceptance is claimed.

## [0.28.0-rc.15] - 2026-12-01

### Added

- Grant an explicitly paired Android device full CC Desk access from one desktop confirmation. Existing read-only pairings require an explicit upgrade.
- Browse the mobile workbench, read verified history, start eligible sessions, reconnect to the original terminal, and manage session lifecycle. Choose light, dark, or system appearance.

### Fixed

- An unavailable simplified conversation returns to the same authorized terminal; incoming acknowledgements from an earlier view cannot enable writes.

### Validation scope

- Native CLI approvals remain in the full terminal. No separate mobile approval card, physical-handset acceptance, or production-relay acceptance is claimed.

## [0.28.0-rc.14] - 2026-11-30

### Fixed

- Publish the shared session list when a verified Codex session has no title in the bounded display sample, including compressed history and archived sessions. A damaged optional title index no longer blocks the list.

### Validation

- Pairing and sharing permissions are unchanged. Unverified session identity and conflicting archive state still prevent an incorrect list. Physical-phone and production-relay acceptance remain unverified.

## [0.28.0-rc.13] - 2026-11-30

### Fixed

- Publish the shared session list when a valid long Codex or Claude session or a clipped OpenCode title is present. Genuine incomplete reads still prevent an incorrect snapshot from being published.
- Retry the read-only catalogue while Android is visible if the desktop is still preparing it. A phone refresh never triggers a history scan.

### Validation

- Use matching desktop and Android test builds. Pairing and sharing permissions are unchanged. Physical-phone and production-relay acceptance are unverified.

## [0.28.0-rc.12] - 2026-11-29

### Changed

- Serve the ordinary remote session list from a desktop-published snapshot. Background reconciliation never blocks a phone refresh; Android distinguishes a preparing snapshot from an empty list. Local archive and delete invalidate older snapshots.

### Validation

- Test channel only. Background scan isolation, stale snapshot rejection, and the pinned catalogue preparation response are verified in automated tests. No physical-phone or production-relay acceptance.


## [0.28.0-rc.11] - 2026-11-29

### Fixed

- Keep the read-only remote catalogue tunnel open for the existing bounded read window, so a desktop inventory taking more than five seconds can return results without a premature disconnect.

### Validation

- Verified with real pinned TLS across an isolated WebSocket mux and a six-second desktop inventory. Test channel only; physical Android and production sharing remain unverified.

## [0.28.0-rc.10] - 2026-11-29

### Fixed

- Keep a verified relay address across desktop restarts without restoring access.
- Separate ordinary session sharing from selection-based terminal grants, and prioritize saved Android devices over setup actions.
- Stop suggesting mobile confirmation for automatic list reads; avoid selecting verified catalogue offers about to retire.
- Reduce repeated synchronous style reads during shared desktop dialog focus handling.

### Validation

- Test channel only; no physical-device or production-relay acceptance was performed.

## [0.28.0-rc.9] - 2026-11-29

### Added

- Route optional Windows whole-desktop access from a paired Android device to the verified official RustDesk client. Desktop authorization stays with RustDesk.
- Continue the latest Antigravity CLI conversation for the current workspace, alongside new and exact-ID modes. Antigravity remains off by default.

### Validation

- Test channel only. Physical unattended remote control/reconnect/revocation and authenticated AGY restoration were not exercised.

## [0.28.0-rc.8] - 2026-11-29

### Fixed

- Restore verified Android pairing records and read-only session lists without requiring a project, CLI, or session picker.
- Keep ordinary sharing and reconnection bound to the device and original consent; stop does not re-enable sharing after a failed relay cleanup.
- Preserve the camera preview aspect ratio when scanning pairing QR codes.

### Improved

- Share open and closed unarchived sessions with one pairing approval, or pair without sharing.
- Set local aliases for paired phones and computers; keep the existing separately approved management and terminal-control paths.


## [0.28.0-rc.7] - 2026-11-27

### Added

- Add bounded Android management of Windows Desk-owned Codex, Claude Code and OpenCode sessions across verified local projects: rename, archive, restore, close and read-only live reconnect.
- Keep archived sessions out of the ordinary list. Authorize a specific paired phone once for a short management window.

### Limits

- Test-channel only. Existing stable and production relay behavior is unchanged. Reconnect does not authorize terminal input.

## [0.28.0-rc.6] - 2026-11-26

### Fixed

- Android waits for the pairing cancellation result. If saving finished first, it shows the paired computer instead of claiming the attempt was cancelled.

## [0.28.0-rc.5] - 2026-11-26

### Improved

- Split Android devices and shared sessions into separate views, retain offline paired computers, and display search coverage.
- Improve manual pairing, recover interrupted local pairing publication, and keep terminal navigation usable without replaying unconfirmed input.

### Limits

- Test-channel only. Does not include a full all-sessions catalogue or lifecycle management and does not change the production Relay.

## [0.28.0-rc.4] - 2026-11-25

### Added

- A dedicated Remote Connections view for first-time Windows setup, Android pairing, and sharing or stopping an explicitly selected session. Windows keeps the signing keys local; Relay administrators receive only public registration details.
- Native Android device pairing by QR or code, a multi-computer shared-session list, and a remote control console with automatically refreshed session output and single-line input plus common terminal keys.
- Separate read-only and control permissions. Desktop approval grants control only to the selected device and session, ends on expiry or revocation, and never automatically resends input with an uncertain delivery result.

### Fixed

- Keep developer-only remote setup and trial panels out of the published desktop UI.

### Validation and limits

- Test-channel prerelease only; stable Latest and production Relay are unchanged. Control covers approved CC Desk sessions on Windows, not device administration or arbitrary remote desktop interaction. Multi-line paste is not enabled.
- Security paths are exercised with real protocol, authorization and session owners using isolated synthetic data. Hardware-backed Android approval on a physical phone and the production relay route are not certified by these checks.

## [0.28.0-rc.3] - 2026-11-24

### Changed

- Keep standard Windows, macOS and Linux installers desktop-only. Do not include the remote Host or browser runtime assets; the separate experimental build remains opt-in.
- Require the exact updater-signed Windows NSIS installer to pass verification, installation, bundled ConPTY diagnostics and uninstallation on a disposable hosted runner before the installer and signature can be uploaded.

### Validation and limits

- This is a Test-channel release candidate; Stable Latest remains unchanged. The package check is not Authenticode or certification of real CLI sessions, mobile remote access or authenticated Antigravity restore.

## [0.28.0-rc.2] - 2026-11-23

### Added

- Include the remote Host and both browser runtimes in the standard Windows package. Remote access is Locked by default and requires explicit setup and authorization.
- Add opt-in, bounded Activity Diagnostics for session and history operations; capture remains off by default.

### Fixed

- Accept bounded RGB values and supported cursor styles in canonical terminal output.

### Validation and limits

- The exact-main test-only Windows installer verified installed startup and normal exit. On WSK-MSI, the ordinary Windows executable verified one rename on a synthetic Codex session, persistence after refresh, and reopening the same session from history after a fresh app launch. A separate official Codex CLI 0.169.1 process read back the same session ID and new name. The isolated Linux run independently verified native synthetic rename and fresh readback.
- A signed RC2 installer, real historical install/return, full authenticated native-terminal coverage (D20), public Relay, phone enrollment and authenticated Antigravity restore remain separately unverified. Antigravity remains off by default. No claim of production remote or unattended readiness.
- This version targets the Test channel; stable Latest remains unchanged. Exact protected-main CI, authenticated coverage and same-run updater signatures are required before publication.

## [0.28.0-rc.1] - 2026-11-17

### Added

- Add opt-in Antigravity CLI profiles with explicit new/conversation/continue argument contracts. Default remains disabled; authentication and real session restore are not certified.
- Integrate a separate local remote-trial build profile with explicit remote-host and both verified browser runtimes. This is a bounded, cancellable trial of at most 60 seconds, not remote functionality delivered by the standard release installers.

### Validation and limits

- Local integrated tests cover isolated production browser/Panel reconnect and idle lease maintenance, cancellation/identity rejection, and AGY argument/default contracts. Synthetic origins, public virtual credentials and a fixture-CA proxy do not prove real phone enrollment or browser-trusted TLS.
- No long-term unattended or cross-App recovery claim. Standard build/release defaults remain unchanged; the separate remote-trial profile is not an installer.
- AGY may consult the OS keyring on launch. Temporary HOME does not isolate credentials; historical smoke isolation is insufficient, not evidence of a credential leak. Real authenticated restore and ordinary desktop acceptance remain unverified.
- RC promotion requires exact protected-main CI, authenticated coverage and three same-run signed updater platforms. Original native All, real installation/return, D20 and live-user acceptance remain separate. No publication is performed by this preparation.

## [0.27.0] - 2026-11-17

### Stable release

- Promote the 0.27 RC12 feature set to the stable channel, including update-channel controls, release/recovery guidance, Codex native archive and eligible permanent deletion, and history/list correctness and performance improvements.
- Preserve the RC12 direct-delete interaction and all source, activity, eligibility and uncertain-result safeguards. Permanent deletion is irreversible; batches do not roll back completed items.
- Antigravity and remote/mobile work are reserved for 0.28 and are not included.

### Validation and limits

- Publication requires successful exact protected-main CI, authenticated native coverage and all three same-run platform updater signatures.
- Live user sessions, installed WebView2 acceptance, original native All, D20 and signed installation/return remain separately unverified. Updater signatures are not Windows Authenticode.

## [0.27.0-rc.12] - 2026-11-16

### Improved

- Reuse bounded backend-held displayed Codex locators for archive preparation instead of scanning unrelated histories. Keep fresh native target reads, source identity and containment checks, and unknown-result reconciliation.
- Preserve unchanged project-group objects and sorted row arrays. A 50-project, 5000-session regression limits one-row updates to one invalidated group rather than all 50; movement, removal and opening-order updates remain covered.
- Remove repeated archived-session delete confirmations from single and batch UI; preserve eligibility, stale-preview and backend execution checks. Permanent deletion remains irreversible.

### Validation and limits

- Local integration passes 197 frontend/stress regressions, type checks, production build, two strict-CSP startup cases and 109 release-policy fixtures. Archive measurements use isolated synthetic RPC peers, not live-user or native-desktop latency guarantees.
- This prerelease uses make_latest=false. Exact protected-main CI, authenticated coverage and three same-release-run updater signatures remain mandatory. Live user sessions, installed WebView2, original native All, D20 and signed installation/return remain separately unverified. Updater signatures are not Windows Authenticode.

## [0.27.0-rc.11] - 2026-11-16

### Fixed

- Match the SQLite canonical cwd and rollout cwd against aliases already verified for the same registered Windows project. Avoid falsely rejecting native Codex archive with SESSION_ORIGIN_AMBIGUOUS while preserving source, header, held-root and native-lock checks.
- Apply the same identity check to archive readback for plain and compressed rollout files. Reject aliases belonging to another registered project, neighboring path prefixes, unadmitted canonical spellings and revoked scopes.

### Validation and limits

- Reproduced the original rejection before the fix. Scope-core passes 310 tests, the focused native archive group passes 35 tests, and related frontend tests pass 118 tests. Strict Rust 1.98.1 all-target Clippy passes. Isolated installed Codex 0.169.0 plain/zstd archive experiments verify unchanged content and unrelated histories. No real user history was modified.
- This prerelease uses make_latest=false. Exact protected-main CI, authenticated coverage and three same-release-run updater signatures remain mandatory. Live user sessions, installed WebView2 acceptance, original native All, D20 and signed installation/return remain separately unverified. Updater signatures are not Windows Authenticode.

## [0.27.0-rc.10] - 2026-11-15

### Fixed

- Isolate malformed JSON, invalid text and incomplete EOF records found during expanded Claude title reads to the affected session. Retain its proven history row while healthy sibling histories refresh.
- Revalidate the original identity-bearing header and preserve file/root stability and authority checks. Reject valid conflicting session records observed before a later content error instead of concealing the conflict as a per-session read failure.

### Validation and limits

- Reproduced the original content-isolation failures on main and mixed identity/content failures on the prior local repair before the final correction. The Rust 1.98.1 scope-core suite passes all 309 tests, including same/cross-chunk JSON, UTF-8, NUL and EOF cases. No real user history was modified.
- This prerelease uses make_latest=false. Exact protected-main CI, authenticated coverage and three same-release-run updater signatures remain mandatory. Live model sessions, installed WebView2 acceptance, original native All, D20 and signed installation/return remain separately unverified. Updater signatures are not Windows Authenticode.

## [0.27.0-rc.9] - 2026-11-14

### Fixed

- Scope pending structured Codex archive admission to the native target instead of globally blocking unrelated closed sessions. Separate requested resume hints from authenticated identities and revalidate complete per-owner snapshots.
- Use the explicit .NET Framework ZIP extraction API during pinned ConPTY preparation, avoiding incompatible auto-loaded PowerShell Archive modules without changing hashes, size bounds or x64 checks.

### Validation and limits

- Preserve target/descendant conflicts, Unknown reconciliation, unknown/raw owners, maintenance, writer ownership and permanent-delete confirmations. Cover restore followed by archive without reopening; ordinary archive adds no confirmation dialog.
- Isolated current Codex 0.169.0 loaded-writer checks do not certify arbitrary CLI versions or live user histories. No real session was archived, restored or deleted by this release preparation.
- This prerelease uses make_latest=false. Exact protected-main CI, authenticated coverage and three same-release-run updater signatures remain mandatory. Existing unavailable-host disclosures are retained; original native All, D20 and signed installation/return remain separately unverified. Updater signatures are not Windows Authenticode.

## [0.27.0-rc.8] - 2026-11-13

### Fixed

- Surface Claude rename display synchronization failures and require the exact renamed record and bounded requested title after readback.
- Read Claude titles beyond long metadata prefixes using one bounded adaptive head/tail observation, with shared byte budgets, unchanged identity checks and incomplete-read disclosure.

### Improved

- Reuse identity-pinned Windows parent directories within one Codex history observation, reducing repeated traversal while retaining fresh file metadata/content, complete scans, source revocation and reparse-point rejection.

### Validation and limits

- Preserve archive, rename, restore and permanent-delete admission, unknown-write fences and owned-process cleanup. No user data migration, restore or deletion is performed.
- This prerelease uses make_latest=false. Exact protected-main CI, authenticated coverage and three same-release-run updater signatures remain mandatory. Performance comparisons use isolated synthetic histories; real sessions have no fixed latency guarantee.
- Live CLI/model sessions, installed WebView acceptance, original native All, D20 and signed installation/return are separate unverified boundaries. Updater signatures are not Windows Authenticode.

## [0.27.0-rc.7] - 2026-11-13

### Fixed

- Complete Codex archive feedback after an exact, physically verified root receipt while all loaded same-source projects refresh in the background; retain source-read warnings, stale-response guards and unknown-write fences.
- Fold repeated archive history reloads within the reader budget and reconcile unknown operations with one fresh shared source scan per offset-zero observation instead of rescanning per target.

### Improved

- Remove standalone Claude recovery and OpenCode native-archive panels. Preserve only safe inline restore of existing Claude recovery records and per-row restore of already natively archived OpenCode records.

### Validation and limits

- Preserve ordinary Desk archive/restore, Codex native archive/delete admission, source identity, operation ownership and permanent-delete confirmations. No data migration, automatic restore, cleanup or deletion is performed.
- Targeted synthetic frontend/native regressions cover completion, background failures, stale receipts, shared scans and retained recovery access. Hosted exact-main CI and authenticated coverage plus three same-release-run updater signatures remain mandatory before publication.
- This prerelease uses make_latest=false. Live CLI/model sessions, installed WebView acceptance for these changes, complete descendants/external writers, D20/native All and signed installation/return remain separately unverified. Updater signatures are not Windows Authenticode. See [feature retirement](docs/archive-feature-retirement.md) and [archive performance evidence](docs/ci-performance.md).

## [0.27.0-rc.6] - 2026-11-12

### Added

- Add a separate Windows Claude recovery area for identity-pinned main transcripts, with persistent recovery receipts and no-overwrite restore. Children, attachments and native indexes are not purged.
- Add reversible Windows OpenCode native archive/unarchive through the pinned official metadata helper, with exact source/schema admission, owned-process cleanup, operation receipts and a separate authenticated UI.
- Add read-only provider deletion diagnostics without enabling Claude or OpenCode permanent deletion.

### Fixed

- Scope Codex archive admission to the selected native session relationship while retaining unknown-owner and mutation fences; keep metadata ownership until the child and Job are settled.
- Accept canonical Windows history paths for rename without weakening source identity checks.
- Include the actual Claude recovery and OpenCode source capability in the independent scope-core test harness, and prepare both helpers before affected Cargo/CI builds.

### Validation and limits

- Add isolated real Windows WebView coverage for Desk archive persistence, Claude recovery and OpenCode archive/restore. The OpenCode path uses production UI, authenticated IPC and the official helper against a newly created synthetic database; it does not launch the OpenCode CLI or a model. Desk storage uses test-host capabilities. These checks do not certify a full installed application or live user data.
- Claude/OpenCode permanent deletion is still unavailable. Reversible recovery/archive does not complete that TODO. Unix mutation, complete native descendants/external writers, real model lifecycle, D20/native All and signed installation/return remain unverified.
- This locally prepared prerelease is not a published release. Stable Latest must remain unchanged (make_latest=false). Exact protected-main CI, authenticated same-run/attempt coverage and three same-release-run platform updater signatures remain mandatory. Updater signing is not Windows Authenticode. See [RC preparation and acceptance boundary](docs/prerelease-0.27-rc6.md).

## [0.27.0-rc.5] - 2026-11-12

### Fixed

- Scope Windows Codex archive admission so unrelated structured Claude, OpenCode and Legacy runtimes no longer block it, while Codex, raw/unknown owners, mutations and maintenance still fail closed.
- Avoid the redundant pre-archive history scan and bound the metadata helper EOF grace after the RPC completes, without releasing owned processes prematurely.

### Improved

- Archive closed and stopped sessions directly with navigation/selection ownership guards; retain stop-and-archive confirmation for live sessions and the separate permanent-delete review and confirmations.

This is a prerelease with make_latest=false; stable Latest remains unchanged. Native archiving remains Windows Codex only. Existing Desk-only markers are not migrated automatically. The official archive may affect native descendants, stop active children and involve other projects; a successful receipt verifies only the root. Exact-source read-only reconciliation and unknown-write fences remain in place. Real Codex archive/delete, installed Windows WebView2, full descendants/external writers, D20/native All and signed installation/return remain unverified. Exact-main CI, authenticated coverage and same-run three-platform updater signatures remain mandatory; updater signing is not Windows Authenticode.

## [0.27.0-rc.4] - 2026-11-11

### Fixed

- Connect Windows Codex native archiving to the official metadata API, verify the physical archived root, and refresh loaded projects from the same source instead of writing a Desk-only display marker.
- Keep pending or unknown writes behind exact-source read-only reconciliation, including restore/rearchive, while preserving source containers, profile/session binding, owned-process cleanup and activity admission.

This is a prerelease with make_latest=false; stable Latest remains unchanged. Existing Desk-only archives are not migrated automatically: restore the display marker before explicitly choosing native archive. Claude/OpenCode keep their Desk-only behavior and Unix native archiving remains unavailable. The official operation may stop active descendants and affect other projects; acknowledged completion proves the root only, never the whole native child tree. Real Codex CLI archive/delete, installed Windows WebView2, full descendants/external writers, D20/native All and signed installation/return remain unverified. Permanent-delete preview, two confirmations and one-shot/source/activity protections are unchanged. Exact-main CI, authenticated coverage and same-run three-platform updater signatures remain mandatory; updater signing is not Windows Authenticode.

## [0.27.0-rc.3] - 2026-11-11

### Improved

- Move permanent-delete review to a dedicated icon on each archived session row and remove the list-bottom module. Preserve exact-target cancellation, separate risk confirmation and read-only receipt access after a row disappears or loses eligibility.

### Fixed

- Stop treating display truncation and bounded metadata as failed source evidence for known natively archived Codex records. Keep exact source/profile/project/session binding, read failures, active/preparing owners and Desk-only archives blocking review, with specific localized reasons.

This is a prerelease with make_latest=false; stable Latest remains unchanged. The two independent confirmations, both risk acknowledgements, 120-second preview lifetime, execution-time native subtree scope and backend one-shot/source/activity protections are unchanged. Claude/OpenCode and Unix permanent deletion remain unavailable. Synthetic history and browser-bridge checks do not certify real Codex CLI deletion, installed WebView2, full descendants/external writers, D20/native All or signed installation/return. Exact-main CI, authenticated coverage and same-run three-platform updater signatures remain mandatory publication gates; updater signing is not Windows Authenticode.

## [0.27.0-rc.2] - 2026-11-11

### Added

- Batch selection, filtering and one shared two-step confirmation for eligible archived Windows Codex roots. Execute each original root sequentially through the existing one-shot deletion protocol, without per-item reconfirmation.

### Fixed

- Bind each deletion preview to the selected root's exact history records, original file identities and content, and configuration instead of the entire catalog, allowing consecutive deletion of different roots from the same source. Recheck the target before native dispatch within the existing deadline.
- Stop unsent batch items on cancellation, observed loss of eligibility, expired tickets or the first blocked, partial or unknown result. Retain independent operation receipts and merge acknowledged refreshes by their original source.

This is a prerelease with make_latest=false; stable Latest remains unchanged. Batches are non-atomic and never roll back completed roots. Existing 120-second preview expiry, native execution-time subtree semantics, unknown-result reconciliation and source/activity protections remain in force. Claude/OpenCode and Unix deletion stay unavailable. Synthetic-file, subprocess and browser-bridge checks do not certify real Codex CLI batch deletion, installed WebView2, full descendants/external writers, D20/native All or signed installation/return. Exact-main CI, authenticated coverage and same-run three-platform updater signatures remain mandatory publication gates; updater signing is not Windows Authenticode.

## [0.27.0-rc.1] - 2026-11-10

### Added

- Explicit Stable, Test and Preview update channels with persisted selection, exact published-release admission, candidate invalidation, bounded update stages and cancellation. Stable remains the default; switching back never silently downgrades.
- Historical version selection and verified manual recovery guidance, local redacted diagnostics, exact-candidate ignore, local update history and retry controls.
- Permanent-delete preview, two separate confirmations, risk disclosure and one-shot receipts for eligible archived Codex roots on Windows. The native root and its execution-time subtree are the scope; preview does not claim a frozen complete descendant inventory. Unknown outcomes require read-only verification rather than automatic replay.

### Fixed

- Restore native Ctrl+V and DOM paste routing for structured Windows Codex sessions without forwarding clipboard text or replaying an uncertain input.
- Retain queryable blocked receipts when permanent-delete previews become invalid before dispatch. After read-only reconciliation acknowledges a delete, refresh its original source even when the selected target has changed.
- Verify Codex compressed histories when the native API reports the logical missing `.jsonl` path, preserving exact source/header identity and bounded reads. Metadata-only rename initialization requests explicit gateway login and adds no login or model call.
- Refresh the exact source after an acknowledged permanent delete, explicitly forward an isolated WebView data directory and preserve frozen audit index bytes across Git checkout.

Candidate limitations: Claude and OpenCode permanent delete remain disabled with provider-specific reasons. Real Codex 0.167 single-root backend deletion has isolated synthetic evidence; permanent-delete document IPC and visible WebView acceptance remain blocked by the retained stage11 instance. Full descendant/partial-failure, Unix, installed-app, account-backed D20, original native All and signed stable-to-RC-to-stable roundtrip acceptance are unverified. Required exact-main CI, coverage bytes and all three updater signatures remain publication gates. This RC must be a GitHub prerelease with `make_latest: false`; stable Latest must remain unchanged. Updater signing does not certify Windows Authenticode.

## [0.26.0] - 2026-11-06

### Fixed

- Promote the RC1-RC3 Codex identity/title/history, supported launcher and terminal-capability corrections. Preserve exact identity and never fold sessions by title or timestamp.
- Accept exactly one leading UTF-8 BOM at the Codex Hook reporter boundary after the original raw 64 KiB cap; keep authentication, metadata/privacy filtering and failure behavior unchanged.
- Retain OpenCode v2 migrated history, selected database-source resolution, authenticated metadata create/rename with exact readback, and eligible database/WAL refresh cues with pure-mode isolation.

This is the stable promotion of the RC3 code, rebuilt from exact protected main with new CI/coverage and three platform updater signatures. Latest and the stable updater advance to 0.26.0; separate 0.27 update/recovery and remote/mobile development is excluded. Synthetic Windows Hook byte-chain regression is verified, but installed Windows WebView, live duplicate-row acceptance, account-backed turns, D20 Layer-C, original native All, real AI naming and installation/return acceptance remain unverified. Updater signing does not certify Windows Authenticode.

## [0.26.0-rc.3] - 2026-11-06

### Fixed

- Accept exactly one leading UTF-8 BOM at the Codex reporter input boundary after enforcing the original raw 64 KiB cap. Preserve JSON/metadata admission, exact authenticated run identity, privacy filtering and silent failure.
- Exercise actual Windows PowerShell transport and the production reporter through isolated authenticated local intake for all three Hook events and special-character installation paths, retaining direct launch and wrong-capability rejection.

This is a prerelease; stable Latest and the stable updater remain unchanged. The development host does not automatically emit the faulting BOM, so the observed prefix is supplied in synthetic input through the real wrapper chain. Live duplicate-row acceptance, installed Windows WebView, D20 Layer-C, original unfiltered native All and real AI automatic naming remain unverified. No real user conversations or model calls are used.

## [0.26.0-rc.2] - 2026-11-06

### Fixed

- Keep Codex exact-ID title and history refresh alive across authenticated events that report a previous identity; never adopt a mismatched turn-event identity.
- Read migrated OpenCode session_v2 history with nullable titles and preserve v1 compatibility. Resolve database paths through selected CLI v2/v1 commands, validate the frozen source and explicitly reject unresolved channel sources.
- Adapt authenticated OpenCode prepare and rename to the official v2 metadata API. Permit absent initial titles, require exact ID/directory and title readback, and never replay an uncertain create or rename request.
- Deliver bounded database/WAL refresh cues for eligible owned OpenCode v2 resume runs through the existing authenticated observer registry. Respect profile revisions, raw/unknown scope and OPENCODE_PURE; preserve exact locator and generation ownership.

This is a prerelease. Stable Latest and the stable updater remain unchanged. Isolated official OpenCode 2.2.5 metadata checks do not certify paid model turns, live activity badges, D20 Layer-C, full installed Windows WebView or real AI automatic naming. The earlier distinct-native-ID field report is not fully certified fixed; no title/time identity merging is permitted.

## [0.26.0-rc.1] - 2026-10-30

### Fixed

- Keep delayed Codex identity pending until an authenticated first event arrives, retain exact-ID title and history projection, and record bounded privacy-filtered identity diagnostics.
- Adapt supported Windows Codex npm and canonical native launch paths without version-string admission; separate launcher and CLI argument ownership. Observe OpenCode without an auxiliary version probe, with at most two same-ID transport retries per run.
- Declare the interactive PTY terminal capability so inherited `TERM=dumb` does not interrupt Codex startup. Preserve Claude Code behavior.

This is a prerelease. The earlier field report of two rows with different native IDs is not root-caused or certified fixed; the restored run's authenticated identity and full installed-app AI naming flow remain unverified. Arbitrary wrappers, legacy native layouts, Unix identity enhancement and future incompatible CLI protocols are not newly certified. Stable Latest remains unchanged.

## [0.25.2] - 2026-10-29

### Fixed

- Refresh authenticated Codex session titles on idle using bounded history rereads.
- Decode title-index records independently and read oversized indexes through the existing bounded held-root window; preserve exact-source names across partial close reads.
- Keep title-based identity merging disabled. Cold tail-external and SQLite-only names remain unsupported; installed-app and real AI naming acceptance remain unverified.

## [0.25.1] - 2026-10-29

### Fixed

- Admit the audited official npm Codex 0.164.0 wrapper for authenticated identity hooks while retaining shim/entry hashes, held-file checks and environment boundaries. Newly launched supported sessions can again follow their exact historical title and fold their history projection.
- Cover late identity, repeated refresh, idle/working, same-title distinct IDs, close/resumed projections and real Node hook-argument forwarding.

CLI hooks must be enabled; existing fallback sessions cannot gain absent startup hooks by refresh. Native executable policy is unchanged. Full installed WebView behavior and real AI automatic naming remain unverified.

## [0.25.0] - 2026-10-22

### Added

- Toggle the session sidebar with Ctrl+B on Windows/Linux or Cmd+B on macOS when workspace focus permits. Editing fields, terminals, IME composition, repeated keydown and existing bindings retain priority; existing wide/compact sidebar states are preserved.

### Improved

- Update Vue/i18n, Vite/esbuild and Vitest while preserving the full discovered test inventory and production browser targets.
- Update compatible Tauri, TLS, certificate and native dependency patches. Align the JavaScript Tauri API with the Rust core and retain the effective application permission surface with explicit denials for newly unused defaults.
- Add opt-in source-bound Rust timing calibration with exact executable, test-name and completion verification. Ordinary CI retains the original harness inventory and partition policy.

### Fixed

- Observe the actual OpenCode redirect fixture response with a bounded poll rather than a fixed sleep, without changing production timeout or uncertain-result retry policies.
- Verify imported icon identity against the actual Vite resource, and explicitly configure OpenCode in isolated browser fixtures. Screenshot baselines and tolerances remain unchanged.

The original native All, account-backed D20 model turns and installed Windows WebView acceptance remain unverified under the existing disclosed-host policy. Dependency upgrades reduce observed npm advisory matches but do not claim all Rust advisories are unreachable or resolved; see docs/dependency-review.md. No hosted CI speedup or universal future CLI compatibility is claimed.

## [0.24.0] - 2026-10-22

### Added

- Promote the reviewed OpenCode native integration, coherent scoped SQLite history and official metadata rename to the stable release alongside Claude Code and Codex CLI.

### Fixed

- Default new settings to Claude Code only while preserving saved choices; retain compact tool brightness and immediate OpenCode history filtering.
- Keep supported OpenCode activity in the shared badges, retain newer Claude hook identities, and preserve Codex title/history, active filtering and keyboard-focus corrections.
- Retain the RC4 supervisor registry-convergence regression without changing production ownership, output or ACK contracts.

Stable packages are rebuilt from the exact merged main source with version 0.24.0, full required CI/coverage and three actual updater signatures. Saving an OpenCode profile changes the workspace schema; older versions may reject that workspace. The official OpenCode 1.19.0 optional-observer scope and all disclosed native/model/WebView evidence gaps remain. This preparation does not remediate existing dependency advisories.

## [0.24.0-rc.4] - 2026-10-22

- Continue the provider defaults, compact switches, immediate OpenCode history visibility, official metadata rename and scoped activity observation from the unpublished rc.3 candidate.
- Make the real supervisor exit/EOF/ACK regression observe process exit and asynchronous registry retirement independently, with a controlled schedule and bounded convergence; preserve production ownership and every output/ACK assertion.
- Retain protected-main CI/coverage and three-platform updater-signature gates, the unchanged stable channel, and the disclosed native acceptance boundaries.

## [0.24.0-rc.3] - 2026-10-22 (unreleased test build)

### Fixed

- Default fresh or missing optional-tool preferences to Claude Code only while retaining explicit saved booleans. Restore the original compact icon toggles and target their internal buttons correctly for disabled opacity.
- Refresh OpenCode history on support changes through the same owned, version-fenced path as other providers, without stopping opened terminals or reviving late reads.
- Rename safely scoped OpenCode sessions through authenticated official GET/PATCH/GET metadata calls, with identity and persistent-title readback and no direct database writes.
- Observe owned OpenCode 1.19.0 sessions through the official plugin event channel. Keep idle distinct from completion, retain outstanding permission/question and error causes, reject late/duplicate events, and revoke disposed plugins. Optional enhancement failures retain the original frozen CLI launch.

This remains a prerelease. Unknown OpenCode versions do not receive the optional observer. Isolated no-model official CLI checks and synthetic browser evidence do not certify account-backed model turns or installed Windows WebView acceptance. Publication still requires exact protected-main CI, authenticated coverage and all three signed platform payloads.

## [0.24.0-rc.2] - 2026-10-21

### Added

- OpenCode as a third owned native CLI: new session, exact-ID resume, raw launch, SQLite history, an official application mark, and explicit capability gates for unsupported picker, rename and archive actions. Older CC Desk versions cannot read a workspace document after an OpenCode profile is saved (`WORKSPACE_INVALID`).
- Per-project OpenCode preferences and history diagnostics. Existing Claude/Codex preferences are preserved; OpenCode defaults to enabled when the third setting is absent.

### Fixed

- Pin OpenCode database, WAL and SHM reads to the selected exact file and a coherent Windows snapshot. Custom `OPENCODE_DB` paths are supported; compiled channel filenames are taken from a bounded official `db path` probe within the admitted data root.
- Keep bounded OpenCode history and invalid metadata from silently hiding earlier sessions or poisoning the whole projection. Retain safe launch behavior when optional preparation is unsupported or unavailable before creation, without replaying an uncertain POST.
- Prevent late Claude Stop hooks from replacing a newer SessionStart identity, preserve Codex wrapper and title fixes, and keep active-session filtering, source warnings and keyboard focus behavior consistent after integration.
- Package the prerelease Windows installer as NSIS without attempting an MSI build that rejects the `rc.N` version.

This release candidate is a prerelease and does not replace the stable Latest release or updater endpoint. Official OpenCode 1.19.0 no-model CLI creation, database-path and readback were verified in isolation; account-backed Layer C and installed Windows WebView acceptance remain separate. Unknown CLI versions or database schemas safely disable optional history/title capabilities while basic CLI launch remains available. Publication still requires the exact protected-main CI, authenticated coverage and three signed platform payloads.

## [0.23.5] - 2026-10-20

### Fixed

- Keep optional Codex observation from blocking Windows Cmd launches for new or resumed sessions, while retaining strict original argument and environment validation
- Forward authenticated Codex hooks outside Cmd CALL for the audited official npm 0.163.0 wrapper, preserving the selected launcher and user arguments; synchronize automatic titles and deduplicate exact native history identities
- Reload history against updated launch-profile revisions without requiring an application restart, while preserving frozen running attempts and rejecting stale reads

The argv transport supports audited direct wrapper paths with absent/empty NODE_OPTIONS; unsupported wrappers, paths or Node options retain the original launch without identity observation. Local checks passed 172 affected frontend cases, type checking, six Codex-identity Rust cases, strict Clippy and a normal debug binary build. Real Codex 0.163.0 probes covered concurrent TUI answers, automatic title readback, ten history refreshes, close-survivor isolation and exact-ID resume, including a shared-home/shared-project variant; model responses used a local synthetic endpoint. Captured safe history/event metadata also passed frontend projection deduplication. These checks do not establish installed Windows WebView2, account-backed D20, unfiltered native All or installation/return acceptance. Historical-version rollback failures remain unresolved. Publication requires exact merged-main CI, authenticated coverage and three same-run signed updater payloads.

## [0.23.4] - 2026-10-20

### Added

- Check for verified desktop updates quietly in the background and show available updates in Settings, while keeping installation user initiated
- Maintain concise English and Chinese release highlights for the application and GitHub, with English as the publication default and complete technical validation disclosure retained in a collapsed section

### Fixed

- Enable Claude Code and its observer for new configurations while preserving saved CLI and observation preferences
- Restore quoted-path Claude activity hooks and exact-source GUI rename admission, including readable conversations whose later working directory differs from their original project
- Bind Codex session hooks to the owned run, synchronize automatic conversation titles and avoid duplicate closed history rows after refresh
- Preserve dismissed history warnings consistently across session lists, notices and details, including partial source failures
- Scope F2 rename and session-list navigation to the focused surface so terminal function keys reach the CLI, and hide Rename when its exact target cannot be modified

Local validation passed the complete Vitest inventory (3,022 cases, two original skips), 66 visual-fixture cases, type checking, strict Rust Clippy, 21 desktop-updater Rust cases, 254 Node-policy cases (six platform-conditional skips) and both English/Chinese production-CSP startup cases. Focused real-xterm keyboard checks passed; isolated real Claude and Codex CLI probes exercised production hooks and the bundled Windows ConPTY without changing user profiles or sessions. These checks do not establish installed Windows WebView2, account-backed D20 certification, unfiltered native All or installation/return acceptance. Publication still requires the exact merged-main ordinary CI, authenticated coverage and all three same-run signed updater payloads.

## [0.23.3] - 2026-10-19

### Fixed

- Fit the real Native CLI terminal inside its visible host so the last row remains complete across cell-height boundaries, fractional DPR, font changes, hide/show and window resizing
- Configure the NSIS installer shell to use the approved application icon
- Preserve actionable, bounded history-source diagnostics and recover readable history without exposing raw upstream errors
- Restore exact-source native session rename admission and use one Rename action with precise target and failure messages
- Refresh only the affected CLI when support is toggled, publish readable profiles despite another source's failure, update Legacy read warnings on failure/success/disable, retain opened terminal titles, and prevent late refreshes from reviving archived or duplicate history rows
- Reload open-tab-only projects, refresh all Legacy projects on root retirement, keep disabled-source projections free of root validation, and discard stale exact diagnostics on retained cached history
- Keep disabled-source warnings hidden across full refreshes and scope diagnostic retries, archive restores and recovery guidance to the original history source
- Fold closed archive aliases only with complete physical-source proof, keep distinct opened owners, and preflight all archive aliases before per-write source ownership checks

Local validation of the final repair chain passed 2,823 fast Vitest cases, type checking and the production build. Earlier focused validation passed the six real-xterm/FitAddon Chromium layout cases at DPR 1/1.25/1.5, 20 native rename cases and 172 projection cases; an uninstalled debug NSIS bundle's seven PE icon frames matched the approved ICO. These are source/component and synthetic-history checks, not installed Windows WebView2, live Claude/Codex last-row acceptance or native installation/return proof. Final source-bound required CI, authenticated coverage and all three same-run signed updater payloads remain mandatory before publication; unfiltered native All and D20 remain separately unverified.

## [0.23.2] - 2026-10-19

### Changed

- Adopt the approved stacked-terminal CC Desk icon in the title bar, About page, browser favicon and Windows/macOS/Linux packaging, preserving the separate Claude Code and Codex CLI session marks

### Fixed

- Preserve the approved icon colors in dark mode when small PNGs are inlined by the production build

Local validation passed all 19 approved source hashes, nine transparent PNGs, seven exact ICO frames, ten exact ICNS representations, deterministic regeneration, 47 targeted component tests, type checking and 82 release-policy fixtures. Both English and Chinese production-browser cases passed under the actual CSP, including favicon bytes and light/dark titlebar/About rendering; the local run used an alternate port because a previous test server could not be stopped by the available Windows identity. Installed taskbar/Start menu, macOS Finder/Dock, Linux icon caches, OS fractional scaling, native All and D20 remain separately unverified. Exact-main CI, authenticated coverage and three same-run signed updater payloads remain mandatory before publication.

## [0.23.1] - 2026-10-19

### Fixed

- Refresh only affected session-history projections and preserve unchanged rows and arrays instead of repeatedly refreshing the complete session list
- Keep trusted source roots, titles and archive state together during reloads and read failures to prevent transient archived or duplicate session rows
- Reproject dependent archive/folding states when native-ID uniqueness or a shared root proof changes, and normalize legacy archive keys to prevent repeated rescans
- Read the latest valid Claude custom title, then AI title, then first prompt consistently across history lists, search, details and opened sessions; invalidate older derived name-cache entries
- Preserve title updates containing separators by encoding row projections structurally instead of concatenating unescaped title fields
- Follow idle Claude CLI `/rename` changes in opened Native and Legacy sessions through coalesced, owner-bound title invalidation without periodic history scans
- Keep source-proven CLI title updates working when the optional hook observer is off or unavailable, and retain complete Legacy history until every replacement page succeeds
- Replace a new session's preparation row as soon as its runtime owner is admitted, before opening-time metadata finishes saving; prevent late saves from reinserting closed sessions
- Make compact density visibly tighten shared controls, project/session rows and workspace spacing through geometry tokens while preserving terminal fonts and control hit targets
- Resolve locked npm tarballs through the official registry instead of fixed regional mirrors while preserving every dependency version and integrity hash

Local validation passed 2,864 Vitest cases with two existing skips using four workers, type checking and the production build. The original concurrent full run hit the unchanged 60-second stress timeout; the unchanged 5,000-session, 30-owner, 120-change stress inventory passed separately and in the four-worker full run. Real source-build WebView2 observations covered close/resume/archive/restore with no full catalog refresh or unrelated row replacement, and real Claude Code 2.1.296 PTY checks confirmed idle rename title notifications and metadata writes. The final post-fix WebView2 interaction/visual rerun remains unverified because desktop capture/input automation failed. Exact-main CI, authenticated coverage and all three same-run signed updater payloads remain mandatory before publication; unfiltered native All/D20 and native historical installation/return remain separately unverified.

## [0.23.0] - 2026-10-18

### Features

- Add session-row dragging to insert a single-line session reference into the active terminal without submitting the prompt

### Changed

- Preserve unchanged project-group identity so a session status update repaints only the affected project
- Coalesce runtime status and attention refreshes for affected projects while preserving complete history and archive projections

### Fixed

- Keep session-reference dragging compatible with Windows native file drops through document pointer events, with cancellation and click suppression
- Refresh restored Legacy sessions after a lost acknowledgement even when restoring the last archive removes its project key
- Escape every terminal control character in session-reference fields, including DEL and C1 controls
- Preserve ordinary click focus and keyboard menus before a session drag starts
- Retry late AI titles within a bounded window and stop on a generated title, changed owner or newer interaction

The complete Linux Chromium no-update visual gate passed all 241 cases in PR60 run 39120741597, and the Windows package installation/relocation gate passed in run 39120741531. The final local full Vitest run passed 2,803 cases with two existing Windows skips. Exact-main CI, authenticated coverage and all three same-run signed updater payloads remain mandatory before publication. Installed Windows WebView2 drag/file-drop behavior, real CLI input, unfiltered native All/D20 and native historical installation/return remain separately unverified.

## [0.22.0] - 2026-10-18

### Changed

- Group mixed-CLI projects under collapsible Claude Code / Codex CLI headers, with per-group status counts and keyboard navigation that skips collapsed rows
- Keep session creation order stable across activity, history refresh failures and restarts; use CLI creation timestamps when available and restore CLI archives before clearing Desk archive markers
- Close three creation-time boundary defects: a Codex thread's creation time no longer depends on whether the current scope registers the project owning an older rollout, a Claude transcript whose first stamped record is an `isMeta` message no longer reports a different creation time under complete versus bounded reads, and an over-long or NUL-bearing timestamp candidate is no longer published (one undecodable optional field rejected the whole history response)
- Drop ten never-imported frontend dependencies (CodeMirror stack, `vue-codemirror`, `v3-infinite-loading`, `macos-traffic-lights`, `vue-draggable-plus`) and the dead `editor-vendor` chunk rule; DESIGN.md now describes the `<textarea>` the app actually uses for multi-line editing
- Move blocking store reads (`get_projects`, `get_project_info`, `get_session_count`, `get_session_details`, `search_session_messages`, `get_app_config`, `get_project_config` and the four Agents/Skills/MCP/Plugins resource scans) onto the blocking pool instead of occupying async IPC workers
- Debounce the native terminal's `ResizeObserver` fit by 80 ms so dragging the window produces one ConPTY resize instead of one per frame; hidden terminals still skip layout work
- Reuse unchanged session-row projection objects when another row's status changes

### Fixed

- Expand the target CLI group when creating a session through the shortcut so the new row stays visible
- Forward native Codex Ctrl+V only on Windows when a bounded executable version probe identifies `codex-cli` 0.163.0 or later; retain the existing clipboard fallback for older, unidentified or unavailable executables
- Preserve one session row when an opened session replaces its history projection
- Reveal forward-slash project paths correctly in Windows Explorer

The complete Linux Chromium no-update visual gate passed all 237 cases in PR58 run 39053275403. Exact-main CI, authenticated coverage and all three same-run signed updater payloads remain required before publication. Installed WebView2, old Codex 0.162.x paste behavior, unfiltered native All/D20 and native installation/return remain separately unverified.

## [0.21.0] - 2026-10-16

### Fixed

- Preserve one physical history row across launch configurations after native rename, concurrent refresh, close, resume and application restart; retain distinct source roots, archive groups and opened process owners
- Restore original-session restart continuity from frozen source provenance instead of silently creating another conversation; reject missing, changed or ambiguous identities
- Separate close and archive hit targets, refresh titles after the first authenticated prompt, retain unread reply attention for folded projects, and restore project-wide close with exact-owner confirmation
- Include user-visible Codex code-review main threads while retaining background-agent filters and exact project association
- Explain observer installation/availability and permission/failure reasons without inventing activity, preserve explicit observer choices, and keep closed rows free of status badges

### Features

- Add verified native Claude rename through pinned official Agent SDK 0.3.301 and Codex rename through its official app-server metadata API, preserving the full interactive TUI and unsubmitted drafts; write once, read back, and never replay unknown outcomes
- Add transactional session-index rebuild with generation publication, write barriers and recoverable unknown-result checks instead of deleting history or configuration
- Show explicit resumed-source or historical-record rename targets and actionable runtime prerequisite errors; refresh exact physical projections and clear only still-matching aliases after native success

Claude GUI rename requires an existing Node.js 22.13+ on the launch configuration PATH, a writable configuration root supporting same-volume hard links, and plain JSONL history. The helper is embedded in the binary with SDK license notices; Node is neither bundled nor automatically installed. Missing prerequisites affect GUI rename only; the existing CLI remains usable and `/rename` in its terminal is the manual fallback. Real idle Claude 2.1.296 rename/resume was checked with synthetic history and no model turn. Busy-writer concurrency, incident-version 2.1.301, installed WebView2, unfiltered native All/D20 and native installation/return remain separately unverified. Cross-platform hosted compilation, exact-main CI/coverage and all three actual updater signatures remain mandatory release gates; local fixtures do not certify those targets or the original incident root cause.

## [0.20.2] - 2026-10-16

- Read Codex `.jsonl.zst` history through bounded streaming decompression so compressed, unarchived sessions appear again; preserve archive containers, exact source/project identity, thread deduplication and corrupt-entry diagnostics
- Keep folded Native display names bound to the adapter's exact history or tab identity; saved names from another root, profile, revision or registered project cannot replace them through a matching UUID
- Fold duplicate Claude history rows again, but only when the backend proves the native source root is the legacy fixed root (`~/.claude`); hiding the closed native twin of an open legacy terminal requires the same proof plus that terminal's own frozen launch evidence, derived from the same environment snapshot written into the command (a `CLAUDE_CONFIG_DIR` override at spawn time, or a `BASH_ENV` startup script that could set one, disables it; a later config change does not retroactively apply to a running terminal). Unknown or different roots keep both projections with their own archive/restore owners
- Carry a folded-away legacy row's own evidence onto the surviving native row: Desk archive entries (legacy stores the bare session id, which the native adapter now recognizes under the same root proof) and the explicitly saved Desk name/opened time (a running native terminal's own saved name, which lives under its history key, still wins). An open terminal keeps its non-archived projection, and resolving a restore settles every origin-ambiguity check before the first write so an ambiguous restore leaves archive metadata untouched
- Reproject the session catalog when the legacy root proof arrives after the first history load, so duplicate rows do not persist until an unrelated refresh
- Show the "history may be incomplete" notice only when entries were actually omitted (read failures), not for every normally bounded Claude observation; entries skipped because no project association could be observed now count as omissions instead of only raising the completeness flag
- Expose the legacy Claude root identity to the frontend via a new read-only command used for the folding proof
- Revalidate the initial physical Legacy root for every projection and bare-ID restore, retire its folding lease after replacement or failed validation, preserve Legacy archive restore owners when Native origins are ambiguous, and revoke prior launch proof before publishing a new PTY generation. Interactive Bash, PowerShell profiles and configured Windows `USERPROFILE` overrides keep their actual root unknown

Windows source-build acceptance confirmed 13 Codex history rows across five projects in the real WebView2 session tree and verified search filtering. Archive drawer interaction, real CLI resume, cross-platform manual acceptance and D20 certification remain unverified; required main CI, authenticated coverage and three-platform signatures remain separate release gates.

## [0.20.1] - 2026-10-15

- Preserve XML-leading user prompts as Claude history titles, retain early tab display names when authenticated history identity arrives, and keep newer known display timestamps across partial reads of the same exact source
- Enable the observer for newly auto-created safe Claude templates; preserve all saved observer choices, including existing templates, without refresh-time profile writes
- Preserve separate Legacy/Native history and archive/restore owners when their source roots cannot be proven identical; a matching session UUID is insufficient to fold them
- Show observed record timestamps for bounded Claude history reads so closed rows keep a display time instead of “—”
- Project sessions without an observation channel (observer off, Codex, connecting) as a neutral running state instead of “Activity unknown”
- Read Claude history until a real title source is observed instead of stopping at `cwd`, widen the bounded title tail to 64 KiB, and drop the short wall-clock gate; only completely observed exit-only sessions without user tasks, assistant/tool work or explicit titles are omitted
- Refresh CLI titles after authenticated Native Claude identity/reply-end receipts, coalescing affected projects per profile; resumed tabs follow the exact source and ordinary output/status/focus changes do not rescan history
- Attribute Claude history rows to the first cwd observed on a supported record type and ignore cwd on unsupported record types, so the legal per-turn cwd changes of a real transcript (subdirectory navigation, letter casing) no longer mislabel a whole source `SOURCE_AMBIGUOUS` once the widened observation window reaches them

Protected-main CI, authenticated exact-source coverage and all three same-run signed platform artifacts remain required before publication. Automatic title refresh shares the existing 1,024-event observer budget; explicit history reads remain available after exhaustion. Real CLI title/rename acceptance, desktop WebView2, unfiltered native All/D20, native historical installation/return and cross-platform manual acceptance remain separately unverified.

## [0.20.0] - 2026-10-14

- Keep session rows in stable first-seen order, cluster Claude and Codex sessions without headings, move Settings to the bottom navigation anchor, and exclude exec-only Codex history
- Handle file drops through the unified terminal host for Legacy and Native sessions while retaining exact runtime ownership
- Save GUI renames as Desk display metadata for running and closed sessions, preserve unsubmitted CLI drafts, and retain exact-source cancellation and stale-completion guards
- Distinguish closed Codex artwork in both themes and suppress closed-row badges while preserving accessible labels and active session states
- Restore closed-history display-name editing without selecting or resuming a terminal, retain admitted rename drafts during queued writes and owned save failures, and reject complete dropped-path batches containing terminal control characters before either input writer
- Adopt all thirteen independently accepted Linux Chromium visual baselines with exact byte provenance; fresh PR51 no-update verification passed all 236 cases without changing tolerance

Protected-main CI, authenticated exact-source coverage and all three same-run signed platform artifacts remain required before publication. Real CLI rename acceptance, desktop WebView2, unfiltered native All/D20, native installation/return and cross-platform manual acceptance remain separately unverified. Historical strict Claude editor-normalization differences remain explicitly recorded failed characterization rows.

## [0.19.0] - 2026-10-14

- Resolve repeated Codex rollout identities to their latest thread history and prefer CLI session names while excluding injected context and automation-only sessions
- Cache bounded Codex display metadata without relaxing scoped filesystem authority, source replacement checks or incomplete-history disclosure
- Restore CLI-owned Codex archives through an explicit one-shot unarchive command, preserve their opening-time metadata, and wait for the exact command owner during application shutdown
- Add independent Claude Code and Codex support preferences for creation and history while retaining open terminal ownership
- Preserve independent Legacy/native history and archive origins even when their CLI session IDs match
- Defer release preflight runner allocation until signed platform builds finish while retaining exact-main CI, coverage and updater signature gates
- Align historical unread-receipt documentation with the existing provenance, generation, exact ACK and bounded application-lifetime cache contracts

Hosted CI and signed publication remain required. Real installed CLI, Windows WebView2, unfiltered native All and native installation/return acceptance remain separately unverified.

## [0.18.12] - 2026-10-12

- Combine each session's application and lifecycle indicators in one fixed icon slot while keeping the Claude and Codex marks recognizable and all existing states visible
- Keep authenticated native Claude reply-end unread until its exact notice is acknowledged, including after background selection and close/history retention within the app's bounded in-memory cache; show permission, input, error and unknown badges with accessible status text
- Respect reduced motion and keyboard, pointer and touch access; verify the focused session behavior and production CSP without changing native CLI ownership

## [0.18.11] - 2026-10-12

- Keep bounded Claude title-tail cwd changes from making an otherwise valid history source unavailable while retaining exact session identity and header ownership checks
- Raise aggregate native history read budgets to 64 MiB and 16,384 entries while retaining per-file caps, deadlines and fail-closed admission
- Keep open terminals ahead of closed history in session lists and preserve relative ordering within each group

## [0.18.10] - 2026-10-12

- Fix the installed application's startup black screen by compiling locale strings through Vue I18n's CSP-compatible AST runtime
- Verify the actual production bundle with the production CSP in a browser, including English/Chinese startup, Projects navigation and lazy Settings loading; make this a required frontend CI step
- Retain strict CSP, authenticated document/IPC boundaries, existing native test inventory and protected-main signed publication gates

## [0.18.9] - 2026-10-12

- Preserve staged input and partial/unknown receipts while a commit is in progress; reclaim only abandoned, uncommitted uploads with a strictly newer sequence
- Reserve clipboard input before asynchronous reads, bind it to the original run and terminal mode, cancel unsent empty/stale intents without blocking later input, and release probed native image resources
- Clear the observed session identity on restart and keep background process-exit synchronization active
- Batch authenticated history observations within the 64-project scope budget, validate each authority check against one workspace snapshot, isolate offline project admission failures, and await replacement owners before publishing grouped results
- Retire superseded profile project scopes and bound document generation floors without forgetting live-document replay guards
- Keep completion and permission attention eligible after activity hints expire, and render distinct read-only resources even when their display fields coincide
- Order Legacy clipboard, keyboard, IME and terminal protocol input through an exact-PTY FIFO with synchronous paste reservation
- Retain exact owned-process control after waiter failures, bind stops to the original request, and finish process, registry and output-stream ownership together before reclaiming a run
- Preserve quoted paths, UNC prefixes and empty arguments in both Legacy launch entry points while passing shell operators and variables literally
- Keep native resume-picker, name and transcript-path semantics for user argv while validating only the separately frozen Desk history locator
- Open normalized Windows UNC and long paths without admitting Explorer switches
- Reject ended-turn activity before status reduction, retain exact PTY boundaries across restart, and freeze each queued Legacy environment/default-option write independently
- Revoke obsolete pending history contexts immediately after profile or project changes so late reads cannot restore removed rows
- Admit the bundled data images under production CSP and retain the complete 5,000-session, 30-owner and 120-change stress workload
- Project native Claude session turn activity onto the tree with coarse arrival-order evidence: allowlisted turn hooks claim working, permission/idle notifications claim waiting for input, Stop falls back to idle, and a 90-second host turn-idle timer bounds stale working claims back to idle. Sessions no longer show the unknown question mark while they are actively working; a failed or disconnected observer still shows unknown. This is a best-effort UI projection, never completion/permission/error causes, and it does not touch authority or ownership
- Keep the bounded subagent hint priority over generic working claims and keep waiting for the user ahead of subagent-started receipts; retired subagent IDs still never revive, and late subagent stop receipts cannot turn an ended turn back to unknown

Protected-main CI, exact-source coverage and the complete signed platform set remain required before publication. Hosted checks and synthetic regressions do not certify real installed CLI, Windows WebView2 or native historical installation acceptance; existing unavailable-host disclosures remain unchanged.

## [0.18.8] - 2026-10-10 (repair candidate)

- Keep permission, completion and waiting-input status independent of which session is selected; preserve exact attention evidence and existing running/closed distinctions
- Recognize authenticated, exact-run Claude subagent start/stop evidence for bounded first invocations; retain permission priority, stale-owner rejection and conservative unknown states after evidence loss or reused agent IDs
- Share a fixed trailing slot between history time and Archive on hover or keyboard focus, expose Archive on touch, and keep the full-size Close control plus menu Archive for ended open sessions
- Observe Claude identity through adaptive bounded headers and read optional AI/custom title metadata from a same-held-file tail; retain exact-source known display titles and avoid saving opening checkpoints as manual renames
- Reuse one authenticated, bounded history observation across consecutive pages and restart an expired continuation once as a whole observation, preserving authority, revocation and absence safeguards

This prepares the authorized combined repair candidate. Disabled observers still provide no live activity evidence, and this release does not enable them or certify real installed CLI behavior. Same-run subagent ID reuse lacks an invocation epoch and remains unknown. A title outside the bounded header/tail remains unknown, and a live newly created tab without an authenticated history identity still lacks automatic-title binding. Cross-project offset-zero scans still repeat; the user’s precise unsupported history entry was not identified. Exact-source hosted checks, reviewed rendered screenshots and signed protected-main release admission remain required; existing platform and native installation acceptance boundaries remain unchanged.

## [0.18.7] - 2026-10-10 (repair candidate)

- Restore closed and historical sessions by clicking their row; already-open rows only select, and nested actions and pending attempts retain exact-owner cancellation and duplicate-launch protection
- Keep source diagnostics dismissible for the acknowledged source state, with bounded details and a specific budget hint
- Read Codex history identity through bounded header chunks instead of consuming complete large rollouts, retain source admission and resource caps, and preserve confirmed display activity when later metadata is partial
- Expose a safe explicit Retry after a source budget failure; retry freshly validates the original session/profile context even when the history row disappears or the default profile changes

This prepares the authorized repair release. Exact-source hosted checks and signed release admission remain required. Synthetic regression tests and sparse large-history fixtures do not certify the user’s installed CLI restoration or its precise failure cause.

## [0.18.6] - 2026-10-10 (repair candidate)

- Reconcile one-click close across exact Windows process control, legacy exit events and native launch receipts; retain live or unconfirmed ownership and preserve newer attempts
- Refresh the closed project's activity snapshot after exact history reconciliation, including delayed native history publication, while background activity keeps rows stable
- Isolate unsupported or unreadable history entries, preserve readable sessions and show bounded partial-source diagnostics; coordinate projection reads and publish history state reactively
- Separate Rust executable production from static checks so test shards can start earlier, preserve all required gates, and record bounded same-source build/timing evidence

This prepares the authorized repair release. Windows process-control, complete exact-source CI and signed release checks remain required before publication. These tests do not certify the user's installed Windows or real Claude/Codex interaction.

## [0.18.5] - 2026-10-10

- Add local animated status icons with specific activity glyphs, passive accessible labels and static reduced-motion rendering; preserve exact-owner status and attention evidence.
- Freeze session ordering from an activity snapshot on entry/explicit refresh. Background activity and selection do not reorder existing rows; closed history requires explicit Resume, and pending exact-source resumes coalesce safely.
- Read narrowly admitted official Claude/Codex CLI history without writing CLI-owned data; expose the dynamic official release directory with exact source and signed package admission.
- Add ordinary signed historical installation with independent complete backup and FreshSettings. The receipt proves installer handoff only, never installation completion; strict reviewed roundtrip and the upgrade-only updater retain their contracts.
- Verify actual process/user admission before disarming ordinary installer cleanup, retain unknown-outcome no-replay guards, and bound test execution with exact-source shard aggregation and disposable-child cleanup.

Validation preserves all original assertions and 35 original ignored tests. Hosted coverage separately discloses 18 Job-free and four unelevated integrations as unverified when their observed host requirements are unavailable. Real installed Windows interaction, native historical installation/return acceptance and arbitrary cross-version data compatibility are not certified. The user's specific Claude history cause was not directly established. CI performance research and its proposed cache/scheduling changes are separate from this release.

## [0.18.4] - 2026-10-10 (unreleased candidate)

- Keep session rows ordered by the last confirmed opening time; switching an already open terminal or receiving background output/status does not move rows or change the selected terminal
- Persist accepted new/reopened/restored ordering independently of activity, retaining project pin/alphabetical order and archive grouping
- Join repeated closes of the exact same attempt without a second stop or an automatic retry; preserve remaining-terminal selection, replacement guards and unconfirmed-stop refusal
- Show the update proxy endpoint and port while masking credentials, and add a bounded official-manifest proxy test with safe results/timing and stale-completion protection

This prepares a repair candidate, not a public release. Real installed Windows interaction and real CLI acceptance remain separate; existing release/source/signature gates stay required.

## [0.18.3] - 2026-10-09 (unreleased candidate)

- Keep pinned project groups first, then sort by displayed project name; session activity no longer changes project order, while recent sessions keep their ordering inside each project
- Resume the selected closed history directly and close the exact owned terminal without a second confirmation; preserve source/configuration/admission checks and cancellation on replacement or navigation
- Move Archive to a trailing quick button for ended/failed rows, remove the duplicate menu entry and keep existing running/unknown safeguards
- Reset Native terminal parser state safely on the first restart so old VT modes, partial control sequences, UTF-8 fragments and queued protocol replies cannot contaminate the new run; activation, recovery, theme changes and hidden terminals retain their content
- Restore historical working/idle/permission/completed/error/closed status distinctions, detail vocabulary, collapsed project counts and the global error/permission badge; share exact-owned window attention and acknowledge only visible, selected, focused non-error causes
- Show separate recent Native Claude event notices and unread reply-end receipts from the existing authenticated optional observer; bind and acknowledge the exact attempt, deduplicate bounded IDs, and request window attention without claiming current completion

Live Native completion/current activity still needs source-owned ordering and explicit turn evidence; observer defaults and unordered-event rejection stay unchanged. See `docs/session-status-semantics.md`. This candidate is not a public release; native platform/rendering and real CLI acceptance remain separate.

## [0.18.2] - 2026-10-09

- Add an optional HTTP/HTTPS proxy for update checks and downloads, separate from CLI launch environment settings; blank uses inherited process/system proxy behavior
- Show fixed update failure codes and stages for network, timeout, manifest, platform, source and signature failures, with upstream updater log details redacted
- Admit official signed releases through their exact tag/source, existing trust key and uploaded asset digests; retain the update in the backend for one confirmed installation after all session owners are quiescent
- Recognize image MIME metadata in clipboard file items for both terminal runtimes; route a single native CLI image-paste shortcut without reading or saving image data

Version preparation does not publish a release. Actual Windows updater installation/restart and real Claude/Codex image-paste acceptance remain separate platform checks.

## [0.18.1] - 2026-10-05 (unreleased candidate)

This entry summarizes changes since the last public release, 0.17.7, including the unreleased 0.18.0 test build. Version preparation does not mean a public release has been published.

### Workspace and CLI support
- Run Claude Code and Codex CLI side by side in one project/session tree, with independent launch configurations and registered projects; preserve existing Claude history through its compatibility adapter
- Replace separate workspace surfaces with one responsive Workspace, Projects and Settings shell, keeping terminal hosts and scrollback mounted across navigation
- Add quick new-session menus, advanced launch options, configuration editing, installed-program discovery and explicit executable confirmation
- Add a searchable cross-project history chooser and direct confirmation for the exact selected historical session; explicit resume of an ended open Claude session retains its original identity
- Add project registration, pinning, display names, hiding and removal with open-session safeguards; project removal preserves project files and CLI history
- Present instructions, settings, MCP, skills, agents and plugins as scoped, read-only resource summaries; provider, credentials and native CLI configuration remain outside Desk's management boundary

### Settings and interaction
- Unify General, Appearance, Terminal, Launch configurations, Shortcuts, Update and About settings in English and Chinese
- Add independent GUI appearance and shared terminal preferences, 16 terminal themes, configurable keyboard shortcuts and allowlisted About diagnostics
- Use shared accessible menus, dialogs, tooltips and notifications, with CLI application marks, circular session-status icons, keyboard navigation and responsive layouts
- Make the trailing × button the sole row/menu Close entry for open sessions, retaining the existing shortcut and exact-owner confirmation; remove duplicate Close/Stop menu entries
- Explain that Close terminates the owned process and clears its terminal display, distinguish saved CLI history from unsaved content, and select another open session or empty-workspace guidance afterward
- Make workspace source warnings dismissible while retaining bounded diagnostic details; improve native titlebar drag targets and centered empty-workspace guidance

### Reliability and security
- Authenticate native document, launch, terminal and resource access; freeze configuration/project/request/run identities and reject stale completions without falling back to the legacy PTY path
- Add ordered staged input, complete paste framing, evidence-based clipboard/IME handling, bounded output acknowledgements/backpressure and exact-owner process cleanup
- Keep uncertain launches and partial/unknown input or storage writes fail-closed, with read-only recovery instead of automatic replay
- Isolate optional observer metadata from process control and redact paths, credentials, prompt/output bodies and raw errors from public diagnostics
- Fix reactive-proxy launch validation, first-time profile revision handling, Windows inherited environment aliases, bounded large-transcript metadata reads and subagent-history filtering
- Add mixed-version storage protection, low-resource/fault coverage and reproducible Rust toolchain pinning for ordinary CI and Windows test packages

- Reduce all frontend log messages to a UTF-8 byte-count summary at the backend entry point; latch transport backpressure immediately at the high watermark
- Correlate native input receipts with frozen request identities and parser-batch mode epochs; show a fixed input-paused diagnostic without replaying pending input

### Historical versions and release status
- Add the official historical-release catalogue and signed-package download/verification, plus guarded Windows recovery foundations and an isolated recovery-manager interface
- Historical-version installation, switching and return-to-previous-version remain unavailable to ordinary users: the production roundtrip gate stays disabled pending real Windows install/start/return acceptance
- Keep the existing 0.18.0 roundtrip acceptance inputs pinned to their original version; they do not certify 0.18.1
- Retain signed-candidate-only automation and disabled public Release/updater promotion; automatic update installation remains unavailable without a trusted promotion contract
- Real Claude Code / Codex CLI Layer-C certification remains pending an authorized target environment. Host/unit CI and reviewed browser screenshots do not replace real CLI, native-platform or roundtrip acceptance

## [0.18.0] - 2026-10-01 (unreleased test build)

### Features
- Add the Native CLI workspace for Claude Code and Codex CLI with independent profiles, registered projects, native new/resume/raw launch entry, authenticated terminal control, and read-only native resource projections

### Reliability
- Add exact request/run/generation recovery, ordered staged input, bounded output ACK/backpressure, observer isolation, mixed-version rollback protection, and low-resource/fault stress coverage
- Keep ambiguous launch and partial/unknown input writes fail-closed without automatic replay

### Security
- Keep native UI behind the authenticated document bridge, remove legacy PTY fallback, redact native diagnostics, and lock native resource panels to projection-only behavior

### Changed
- Unify Claude Code and Codex CLI in one project/session workspace; preserve existing Claude history through its runtime adapter
- Localize Native CLI workspace controls in English and Chinese and expose both Claude Code and Codex documentation from About
- Align product, architecture, persistence, roadmap, and release documentation with the dual-CLI boundary
- Keep release automation candidate-only; public publishing remains disabled pending an explicit promotion design

### Fixes
- Copy validated native launch actions without cloning reactive store proxies, fixing new Claude and Codex session startup
- Refresh the shared workspace revision before creating a missing safe CLI profile, fixing sequential first-time setup of both CLIs
- Hand off selection after closing an active session and acknowledge failed action requests without discarding newer requests

### User feedback
- Use explicit native titlebar drag targets, corresponding CLI application marks and circular session status icons
- Remove project expand/collapse tooltip bubbles and center the empty workspace guidance

### Verification
- Record D22-D27 execution evidence in the repository
- Keep D20 real Claude Code / Codex CLI Layer-C certification BLOCKED until an authorized target environment supplies real evidence

## [0.17.7] - 2026-09-20

### Fixed
- Preserve complete pasted prompts on affected Windows systems by bundling a verified app-local Microsoft ConPTY runtime
- Stop startup instead of silently falling back when the bundled console runtime is missing or invalid

### Tests
- Add real Claude prompt-integrity coverage for large plaintext, JSON, consecutive pastes, and direct and production-shell launches
- Add installer, relocation, and fail-closed validation for the bundled runtime

## [0.17.6] - 2026-09-11

### Fixed
- Generate updater manifests from the resolved release tag instead of the triggering branch
- Reject invalid updater manifest tags before publishing release assets
- Mark each stable GitHub Release as the latest update source

### Tests
- Add CLI regression coverage for main-branch release builds

## [0.17.2] - 2026-08-30

### Fixed
- Pace large PTY writes on Windows to prevent ConPTY input loss during sustained paste bursts

### Tests
- Allow slow Windows runners enough time to verify 128 KiB paste transport integrity

## [0.17.1] - 2026-08-30

### Fixed
- Fix native paste interception while terminal elements are still initializing
- Prevent valid multiline JSON from being truncated through Windows ConPTY
- Preserve non-JSON multiline paste content and avoid duplicate paste dispatch

### Tests
- Add transport and Claude CLI paste regression coverage with shared fixtures

## [0.17.0] - 2026-08-30

### Features
- Add image paste forwarding when the clipboard contains no text, using the Claude CLI platform shortcut
- Add a shared design token system for consistent light and dark themes

### Fixed
- Normalize pasted annotation punctuation for consistent display
- Keep nested sidebar controls keyboard-accessible without toggling their parent item

### Changed
- Document the CC Desk visual system and product direction
- Add contrast and sidebar keyboard regression coverage

## [0.16.0] - 2026-08-17

### Features
- Add permanent deletion for archived sessions across projects
- Add persistent session-name indexing to speed up startup and history loading

### Fixed
- Fix long-paste rendering so carriage returns no longer hide earlier text
- Preserve project visibility and error details when session scans encounter invalid paths or I/O failures
- Keep cache state consistent after forced reloads fail

## [0.15.0] - 2026-07-21

### Features
- Integrate focus queue states directly into the session list
- Add per-session attention indicators and project-level status summaries

### Changed
- Remove the separate focus queue panel to streamline session navigation

## [0.14.0] - 2026-07-20

### Features
- Rebrand the independently maintained project as CC Desk
- Add a coral radial application icon with a subtle Chengdu bamboo detail
- Add multi-project navigation, project aliases, focus queues, and safer concurrent state updates
- Add GitHub-based signed updater manifests for Windows, macOS, and Linux

### Changed
- Document the original CC-Box source and preserve MIT attribution
- Keep `~/.cc-box`, `CC_BOX_*`, hook headers, and existing terminal theme IDs for upgrade compatibility
- Move application updates and release metadata to the independent CC Desk GitHub repository

## [0.13.1] - 2026-07-03

### Features
- Drop files inside the current project now insert relative paths into the terminal

### Fixed
- Disabling a user-scope plugin now hides its skills/agents/mcp from the sidebar panels immediately

## [0.13.0] - 2026-07-02

### Features
- Add user-level enable/disable toggle for skills / agents / mcp / plugins in sidebar (move to ~/.cc-box/disabled/ for skill/agent/mcp, claude plugin enable/disable for plugin)
- Add ToggleSwitch component with disabled state greyscale rendering
- Add multi-window safety: atomic file ops + conflict detection, optimistic update with rollback on failure

### Fixed
- Fix plugins panel filtering out disabled plugins, making them impossible to re-enable from UI
- Fix plugin toggle alignment in plugin header

## [0.12.8] - 2026-06-27

### Fixed
- Fix WebGL glyph corruption after long sessions by dispose + reload entire WebGL addon every 5 minutes (xterm.js designed renderer switch path, buffer untouched)
- v0.12.7 resize(rows-1)+resize(rows) was unreliable: xterm.js Buffer.resize is not lossless on row round-trip, caused duplicate last two lines
- Fix potential black screen on GPU context loss: onContextLoss now triggers full reload instead of dispose-only

## [0.12.7] - 2026-06-27

### Fixed
- Fix WebGL glyph corruption after long sessions: trigger real term.resize (rows-1 then restore) every 5 minutes to force full renderer rebuild. This matches the user-verified resize recovery path (clearTextureAtlas + refresh was unreliable and caused page distortion).
- Restore WebGL renderer for table/box-drawing continuity (revert v0.12.4 DOM renderer that showed visible cell gaps)
- Unify terminal disposal via disposeTerminal helper to prevent timer leaks

## [0.12.6] - 2026-06-26

### Fixed
- Fix WebGL glyph corruption after long sessions: combine clearTextureAtlas + term.refresh for full redraw (clearTextureAtlas alone caused page distortion during 5-min refresh)
- Restore WebGL renderer for table/box-drawing continuity (revert v0.12.4 removal that caused visible cell gaps in DOM renderer)
- Unify terminal disposal via disposeTerminal helper to prevent atlas timer leaks

## [0.12.5] - 2026-06-26

### Fixed
- Fix long-session glyph corruption (boxes with random ASCII letters) by periodically clearing WebGL texture atlas every 5 minutes, working around @xterm/addon-webgl@0.19.0 race condition bug (xtermjs/xterm.js#4325)
- Unify terminal disposal via disposeTerminal helper to prevent atlas timer leaks across tab close / restart / unmount

### Changed
- Restore WebGL renderer for better table/box-drawing continuity (DOM renderer showed visible gaps between cells)

## [0.12.5] - 2026-06-26

### Fixed
- Fix long-session glyph corruption (boxes with random ASCII letters) by periodically clearing WebGL texture atlas every 5 minutes, working around @xterm/addon-webgl@0.19.0 race condition bug (xtermjs/xterm.js#4325)
- Unify terminal disposal via disposeTerminal helper to prevent atlas timer leaks across tab close / restart / unmount

## [0.12.4] - 2026-06-25

### Fixed
- Fix terminal mojibake on long sessions via stateful PtyDecoder (UTF-8 priority + GBK per-segment scan)
- Fix multi-byte character corruption across PTY read boundaries (incomplete UTF-8 / GBK lead bytes)
- Fix xterm.js mixed CJK/emoji rendering: enable Unicode 11 width table, add emoji font fallback
- Fix terminal bottom row clipping caused by non-integer line height (fit precision)

### Changed
- ProviderCard always shows activate button (reactivate when already active) to reapply modified config
- Simplify read_output_loop from ~100 to ~50 lines using PtyDecoder
- Remove obsolete utf8_complete_boundary and utf8_seq_len helpers

## [0.12.4] - 2026-06-25

### Fixed
- Fix terminal mojibake on long sessions via stateful PtyDecoder (UTF-8 priority + GBK per-segment scan)
- Fix multi-byte character corruption across PTY read boundaries (incomplete UTF-8 / GBK lead bytes)
- Fix xterm.js mixed CJK/emoji rendering: enable Unicode 11 width table, add emoji font fallback
- Fix terminal bottom row clipping caused by non-integer line height (fit precision)

### Changed
- ProviderCard always shows activate button (reactivate when already active) to reapply modified config
- Simplify read_output_loop from ~100 to ~50 lines using PtyDecoder
- Remove obsolete utf8_complete_boundary and utf8_seq_len helpers

## [0.12.4] - 2026-06-25

### Fixed
- Fix terminal mojibake on long sessions: replace whole-buffer GBK fallback with greedy per-character scan (UTF-8 priority + GBK per-segment), so mixed UTF-8/GBK output no longer corrupts UTF-8 content
- Fix multi-byte character corruption across PTY read boundaries via stateful PtyDecoder
- Fix utf8_complete_boundary missing mid-buffer invalid bytes that triggered spurious GBK fallback

### Changed
- Introduce stateful PtyDecoder replacing carry buffer + boundary + decode_output triplet
- Rewrite decode_output with greedy scan: ASCII fast path, UTF-8 multibyte priority, GBK double-byte fallback, U+FFFD last resort
- Simplify read_output_loop from ~100 to ~50 lines
- Remove obsolete utf8_complete_boundary and utf8_seq_len helpers

## [0.12.3] - 2026-06-25

### Fixed
- Fix terminal mojibake on mixed UTF-8/GBK output: replace whole-buffer GBK fallback with greedy scan (UTF-8 multibyte priority, GBK double-byte fallback per segment, U+FFFD last resort)
- Fix multi-byte character corruption across PTY read boundaries (incomplete UTF-8 sequences and GBK lead bytes now buffered to next read)
- Fix utf8_complete_boundary missing mid-buffer invalid bytes by replacing with stateful PtyDecoder::find_safe_boundary

### Changed
- Introduce stateful PtyDecoder replacing carry + utf8_complete_boundary + decode_output triplet
- Rewrite decode_output with platform-unified greedy scan (remove #[cfg(target_os = "windows")] branch)
- Remove unused utf8_complete_boundary and utf8_seq_len helpers
- Simplify read_output_loop from ~100 lines to ~50 lines

### Tests
- Add 17 PtyDecoder tests covering cross-read UTF-8/GBK, isolated invalid bytes, flush, deadlock prevention, performance baseline (10KB < 100ms)
- Add 5 decode_output tests covering UTF-8+GBK mixing, isolated invalid bytes, 4-byte emoji, all-platform GBK

## [0.12.2] - 2026-06-22

### Fixed
- Fix terminal mojibake: PTY output now decodes via UTF-8 with GBK fallback, resolving black-block (U+FFFD) garble from Windows Chinese subprocesses (cmd.exe, git)

## [0.12.1] - 2026-06-17

### Fixed
- Fix restart tab failing with "Could not dispose an addon that has not been loaded" error when terminal element wait timed out before term.open()

## [0.12.1] - 2026-06-17

### Fixed
- Fix restart tab failing with "Could not dispose an addon that has not been loaded" error when terminal element wait timed out before term.open()

## [0.12.1] - 2026-06-17

### Fixed
- Fix restart tab failing with "Could not dispose an addon that has not been loaded" error when terminal element wait timed out before term.open()

## [0.12.1] - 2026-06-17

### Fixed
- Fix restart tab failing with "Could not dispose an addon that has not been loaded" error when terminal element wait timed out before term.open()

## [0.12.0] - 2026-06-17

### Features
- Add Claude CLI version history: list all available versions in Settings > Update with one-click install to ~/.local/bin/
- Support canceling in-progress Claude CLI downloads with partial-file cleanup
- Reuse local cached downloads when file size matches OSS record
- Switch startup check to local-only: no HTTP request to latest.json, just read installed version
- Maintain deps/claude/versions.json in OSS via download-deps.js with full version history
- Add rebuild-claude-versions.js to reconstruct versions.json from local releases
- Show Reinstall button for in-use version, Install for others

### Changed
- Sidebar update badge no longer driven by Claude CLI updates (CC-Box app updates only)
- Rename Download to Install and Installed to In Use in Claude CLI card
- Auto-detect running Claude process before install and prompt user to terminate

## [0.11.1] - 2026-06-16

### Fixed
- Fix terminal rendering glitches (floating characters, ghost overlap, misaligned CJK text) by enabling WebGL renderer (@xterm/addon-webgl)
- Restore per-platform font fallback: declare monospace CJK fonts on Windows/Linux to prevent cell-width miscalculation
- Remove padding interference on .xterm element that caused FitAddon column count errors

## [0.11.0] - 2026-06-12

### Features
- Add dark theme support with warm color palette
- Theme syncs across GUI, terminal (xterm.js), and CodeMirror editors
- Theme preference persists to config file
- SVG icons auto-invert colors in dark mode
- Enable dark theme option in Settings > Appearance

### Fixed
- Fix hardcoded colors in SVG icons (agents, mcp) to support theming
- Fix session panel action buttons text color in dark mode
- Fix empty-state button text color consistency

## [0.11.0] - 2026-06-12

### Features
- Add dark theme support with warm color palette
- Theme syncs across GUI, terminal (xterm.js), and CodeMirror editors
- Theme preference persists to config file
- SVG icons auto-invert colors in dark mode
- Enable dark theme option in Settings > Appearance

### Fixed
- Fix hardcoded colors in SVG icons (agents, mcp) to support theming
- Fix session panel action buttons text color in dark mode
- Fix empty-state button text color consistency

## [0.10.9] - 2026-06-10

### Features
- Add closeAllTabs/closeOtherTabs buttons to session panel
- Add plugin scope MCP support with env var expansion

### Improvements
- Refactor MCP loading from subprocess to direct JSON file reading
- Faster MCP panel loading without spawning claude process

### Fixed
- Fix MCP stdio client params null issue
- Fix MCP response id matching loop
- Add env injection support for stdio MCP servers

## [0.10.8] - 2026-06-03

### Fixed
- Fix session status staying working when Claude waits for tool permission (handle permission_prompt notification)
- Fix pending state incorrectly re-triggering when user switches tabs after work completes
- Fix recap/auto-compact after Stop incorrectly restoring working state (add turnEnded guard)
- Fix wrong notification_type mapping: add both permission_prompt and worker_permission_prompt
- Fix PreCompact/PostCompact events not registered in hooks.json
- Fix missing event data extraction for tool_name, agent_id, notification_type etc.
- Fix macOS build error in platform.rs (temporary value lifetime)
- Bump plugin version to 1.1.0 with PreCompact/PostCompact support

## [0.10.8] - 2026-06-03

### Fixed
- Fix session status staying working when Claude waits for tool permission (handle permission_prompt notification)
- Fix pending state incorrectly re-triggering when user switches tabs after work completes
- Fix recap/auto-compact after Stop incorrectly restoring working state (add turnEnded guard)
- Fix wrong notification_type mapping: add both permission_prompt and worker_permission_prompt
- Fix PreCompact/PostCompact events not registered in hooks.json
- Fix missing event data extraction for tool_name, agent_id, notification_type etc.
- Fix macOS build error in platform.rs (temporary value lifetime)
- Bump plugin version to 1.1.0 with PreCompact/PostCompact support

## [0.10.8] - 2026-06-03

### Fixed
- Fix session status staying working when Claude waits for tool permission (handle permission_prompt notification)
- Fix pending state incorrectly re-triggering when user switches tabs after work completes
- Fix recap/auto-compact after Stop incorrectly restoring working state (add turnEnded guard)
- Fix wrong notification_type mapping: permission_prompt did not exist in CLI source
- Fix PreCompact/PostCompact events not registered in hooks.json
- Fix missing event data extraction for tool_name, agent_id, notification_type etc.
- Bump plugin version to 1.1.0 with PreCompact/PostCompact support

## [0.10.7] - 2026-06-03

### Fixed
- Fix session status monitoring: only idle_prompt notification ends turn, not all notifications
- Fix recap after Stop: add turnEnded guard to prevent recap/internal ops from restoring working state
- Fix pending state not cleared when user is watching the tab
- Fix permission_prompt/worker_permission_prompt notifications: now correctly set pending while waiting for user approval
- Fix notification_type mapping to match actual Claude Code CLI values

### Features
- Add PreCompact/PostCompact hook event registration and monitoring
- Add structured data extraction for all hook events (tool_name, agent_id, notification_type, etc.)
- Add 37 Rust tests and 31 TypeScript tests for hook event processing and status monitoring

## [0.10.6] - 2026-05-23

### Fixed
- Fix macOS terminal blank content caused by non-monospace CJK font in xterm fontFamily
- Fix macOS update relaunch blocked by ACL (add process plugin permission)
- Fix macOS ARM64 auto-update platform key (darwin-aarch64)

## [0.10.5] - 2026-05-23

### Fixed
- Fix macOS update relaunch blocked by ACL (add process plugin permission)
- Fix macOS ARM64 platform key in auto-update (darwin-aarch64 instead of darwin-x86_64)

## [0.10.4] - 2026-05-23

### Fixed
- Fix npm-installed Claude CLI not detected on Windows (use cmd /C to support .cmd files)
- Fix macOS Apple Silicon detected as x64 (use sysctl instead of HOSTTYPE env var)
- Fix Linux ARM64 detected as x64 (use uname -m instead of HOSTTYPE env var)
- Fix installed Claude not having highest PATH priority after update
- Implement persistent PATH on macOS/Linux (write to ~/.zshenv or ~/.bashrc)

## [0.10.3] - 2026-05-21

### Fixed
- Add CJK font fallback (Microsoft YaHei, PingFang SC, Noto Sans CJK SC) for proper Chinese character rendering in terminal

## [0.10.2] - 2026-05-20

### Fixed
- Fix duplicated arrow and plus symbols in back and add-variable buttons

### Improved
- Add dedicated Custom Provider button in preset panel category row
- Add i18n support for Custom Provider label

## [0.10.1] - 2026-05-19

### Features
- Add Claude CLI update check from OSS in settings
- Auto-check Claude CLI updates on startup with badge notification
- Detect running Claude processes before update with confirmation dialog
- Kill all PTY tabs and Claude processes before updating

## [0.10.0] - 2026-05-18

### Features
- Add Windows Explorer right-click context menu: "Open with CC-Box" on folders and "Open CC-Box Here" on directory background
- Support opening project from CLI argument (cross-platform)
- Distinguish existing vs new project when opening from context menu

### Fixed
- Fix NSIS installer hook macro names for Tauri 2 compatibility

## [0.9.3] - 2026-05-18

### Fixed
- Fix working status not restoring after permission grant or plan confirmation
- Add missing always-on-top shortcut in settings shortcuts section
- Remove unused ShortcutsModal component

## [0.9.2] - 2026-05-17

### Features
- Add always-on-top toggle with pin button in terminal header (Ctrl+Shift+T / Cmd+Shift+T)

## [0.9.1] - 2026-05-16

### Fixed
- Fix session resume from home page not opening the correct session due to watcher race condition
- Fix active tab switching to wrong tab when returning to the same project
- Fix history sessions not refreshing after new session starts

### Improved
- Refactor history sessions to per-project caching for faster project switching

## [0.9.0] - 2026-05-15

### Features
- Add one-click update with custom confirmation dialog when active PTs detected
- Add manual download button opening GitHub Releases page
- Add i18n support with Chinese/English language switching
- Add useTimeFormat composable for localized relative time display

### Fixed
- Fix session name using last message instead of first user message
- Fix history session list reloading on resume (unnecessary full reload)
- Fix UI lag when closing tabs by deleting tab before async PTY kill

## [0.7.0] - 2026-05-14

### Fixed
- Add tests for startup environment variables (frontend 5, backend 6)
- Fix Windows CI: configure MSVC linker for windows-2022 runner

## [0.6.5] - 2026-05-14

### Fixed
- Add tests for startup environment variables (frontend 5, backend 6)

## [0.6.5] - 2026-05-14

### Fixed
- Add tests for startup environment variables (frontend 5, backend 6)

## [0.6.4] - 2026-05-12

### Fixed
- Preserve user startup options (skipPermissions, customArgs) when switching projects

### Changed
- Change Claude CLI auto-install path to standard .local/bin directory

## [0.6.3] - 2026-05-12

### Fixed
- Fix update info sync between sidebar and update store on startup
- Settings panel now shows update info immediately without re-check

## [0.6.2] - 2026-05-12

### Fixed
- Fix pending status not showing on home page Recent Sessions
- Fix pending incorrectly cleared when user is on home page
- Fix pending badge showing for all projects instead of current project only
- Show working/pending status indicators on home page session list
- Improve update check error display with specific message

## [0.6.1] - 2026-05-11

### Features
- Show running status dot for active sessions in Recent Sessions
- Show running session count on projects
- Merge active tabs into Recent Sessions list

### Fixed
- Fix resume session not opening when returning to same project
- Fix clicking already-running session creating duplicate PTY
- Fix historySessions duplicate keys Vue warning
- Fix readonly computed assignment error in TerminalView

## [0.6.0] - 2026-05-11

### Features
- Add auto-install system for Claude CLI and Git portable from OSS
- Add dependency download script for OSS distribution
- Add install progress UI with cancel support
- Unified dependency management for better first-run experience

### Changed
- Improve startup checks with install detection
- Add installer module to handle downloads and PATH setup

## [0.5.2] - 2026-05-10

### Features
- Add automated release script with full workflow
- Switch update system to Alibaba Cloud OSS for better China access
- Add download cancellation support
- Unify version management from package.json

### Changed
- Remove GitHub Actions workflow (migrated to local script)
- Improve update UI with manual download and cancel options

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.7] - 2026-04-30

### Fixed

- Claude CLI not found on macOS/Linux when launched from GUI (Finder/Dock/desktop)
- GUI apps don't inherit terminal PATH, now refreshes PATH from login shell

## [0.2.5] - 2026-04-29

### Fixed

- Projects list not loading when content height is too short to trigger scroll
- Claude CLI not launching on Mac with npm installation (cli.js symlink detection)
- Claude CLI not launching when path contains spaces (Windows)
- Node.js script detection for various installation methods (exe, npm shim, cli.js)

### Added

- "Load More Projects" button for manual loading trigger
- Claude launcher type detection and caching (direct/node)
- Claude launcher type saved to config for faster startup

### Changed

- Default terminal font size changed to 12px (from 14px/10px inconsistency)
- Improved Claude CLI startup detection for multiple installation types
- Updated terminal integration and startup checks documentation

## [0.2.4] - 2026-04-29

### Added

- Alt+N/Alt+R shortcuts for new/restart session (terminal view only)
- Shortcut hints on session buttons (Alt+N, Alt+R)
- Sidebar data preload on startup (skills, agents, MCP servers, plugins)
- Spawn new app instance instead of multi-window (Ctrl+Shift+N)

### Fixed

- Terminal copy not working (Ctrl+C with selection, Ctrl+Shift+C)
- Console window flash on Windows (CREATE_NO_WINDOW flag)
- New/restart session shortcuts not triggering (event listener timing)
- Window snap shortcuts not working (arrow key lowercase)
- Sidebar data not loading on app startup

### Changed

- Refactored sidebar store to support preloaded data
- Panel components now use centralized sidebar store
- Updated keyboard shortcuts documentation

## [0.2.3] - 2026-04-28

### Added

- Keyboard shortcuts reference in docs/interaction.md
- Session rename functionality in sidebar
- Empty state UI for sessions panel

### Fixed

- Terminal instances destroyed on view switch
- Focus issues after window restoration
- Keyboard shortcut interference between views

### Changed

- Refactored keyboard shortcuts handling (capture phase)
- Improved PTY lifecycle management
- Window title updates based on project folder

## [0.2.1] - 2025-04-27

### Added

- Global settings overlay accessible from any view (welcome, projects, terminal)
- Settings button in ProjectSelectView header (next to "Projects" title)
- Use app icon in About section instead of placeholder text

### Changed

- `Ctrl+,` shortcut now opens settings from any view
- Menu bar Settings/Shortcuts works in all views (not just terminal)
- Settings panel now displayed as global overlay instead of inline in terminal view

## [0.2.0] - 2025-04-27

### Added

- Settings panel with appearance, shortcuts, startup, and about sections
- Update check functionality (check GitHub Releases for new versions)
- Clipboard-manager plugin for paste support (Ctrl+V)
- Window snap buttons (snap to left/right half of screen)
- Custom app icons (claude-color design)
- `.idea/` to gitignore for JetBrains IDE users

### Fixed

- Window decorations missing in dev mode (added `decorations: true` to config)
- Sidebar toggle not working when settings panel is open
- Removed unused `-webkit-app-region` CSS (for borderless window)

### Changed

- Right-click disabled in production build for cleaner UX
- UI color system refinements (artisan terminal theme)
- Improved sidebar panel toggle logic

## [0.1.0] - 2025-04-24

### Added

- Initial release
- Multi-terminal support with xterm.js + portable-pty
- Sidebar panels: Sessions, Skills, Agents, MCP Servers, Plugins
- Project quick launch with per-project options
- Native terminal experience (runs real Claude CLI)
- Cross-platform builds (Windows, macOS, Linux)
- CI/CD with GitHub Actions
