package cn.ccdesk.android;

import android.app.Activity;
import java.nio.ByteBuffer;
import java.security.SecureRandom;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ScheduledThreadPoolExecutor;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;

/** Android UI driver. Only the real retained Rust owner grants eligibility. */
final class NativeDesktopBackend implements DesktopBackend {
    private static final int FAST_HISTORY_POLLS = 5;
    private static final long FAST_HISTORY_POLL_MS = 80;
    private final Activity activity;
    private final Runnable onChanged;
    private final java.util.function.Consumer<Desktop> onProjectionChanged;
    private final DesktopStore store;
    private final PairingRecoveryJournal recovery;
    private final ScheduledThreadPoolExecutor executor = new ScheduledThreadPoolExecutor(1);
    private final AtomicBoolean closed = new AtomicBoolean();
    private final Map<UUID, Connection> paired = new ConcurrentHashMap<>();
    private Attempt pending;
    private volatile PairingDispatch pairingDispatch;

    private NativeDesktopBackend(Activity activity, DesktopStore store, Runnable onChanged,
            java.util.function.Consumer<Desktop> onProjectionChanged) {
        this.activity = activity;
        this.store = store;
        this.recovery = new PairingRecoveryJournal(activity);
        this.onChanged = onChanged;
        this.onProjectionChanged = onProjectionChanged;
        executor.setExecuteExistingDelayedTasksAfterShutdownPolicy(false);
    }

    static NativeDesktopBackend load(Activity activity, DesktopStore store, Runnable onChanged,
            java.util.function.Consumer<Desktop> onProjectionChanged) {
        try {
            System.loadLibrary("cc_desk_android_native");
            // Calls a real symbol when loading so unsuitable/mismatched libraries cannot activate.
            if (nativeAndroidAbiVersion() != 3 || nativePairingState(0) != 0) return null;
            return new NativeDesktopBackend(activity, store, onChanged, onProjectionChanged);
        } catch (SecurityException | LinkageError ignored) {
            return null;
        }
    }

    @Override public void redeemInvite(PairingInvite invite, IdentityProvider keys,
            EnrollmentCallback callback) {
        if (closed.get()) { callback.state(EnrollmentState.UNAVAILABLE); return; }
        char[] chars = invite.copyCode();
        byte[] code = new byte[chars.length];
        for (int i = 0; i < chars.length; i++) code[i] = (byte) chars[i];
        Arrays.fill(chars, (char)0);
        PairingDispatch dispatch = new PairingDispatch();
        pairingDispatch = dispatch;
        executor.execute(() -> {
            cancelPending();
            if (closed.get()) { Arrays.fill(code, (byte)0); return; }
            UUID id = UUID.randomUUID();
            Attempt attempt = new Attempt(invite, id, callback, dispatch);
            pending = attempt;
            try {
                if (dispatch.cancelled()) return;
                // Local challenge only; never present it as a remotely verified hardware attestation.
                HardwareIdentity endpoint, relay, approval;
                try {
                    endpoint = provision(keys, id, HardwareIdentity.Usage.ENDPOINT);
                    relay = provision(keys, id, HardwareIdentity.Usage.RELAY);
                } catch (Exception | LinkageError unavailable) {
                    fail(attempt, EnrollmentState.HARDWARE_UNAVAILABLE);
                    return;
                }
                try {
                    approval = provision(keys, id, HardwareIdentity.Usage.APPROVAL);
                } catch (Exception | LinkageError unavailable) {
                    fail(attempt, approvalKeyFailure());
                    return;
                }
                attempt.facade = new NativeKeystoreBridge(activity, id, endpoint, relay, approval);
                if (closed.get()) { cancelPending(); return; }
                recovery.stage(attempt.link);
                if (!dispatch.begin()) return;
                attempt.handle = nativeBeginPairing(attempt.facade, localId(id),
                    invite.relay.toString(), code, invite.hostCommitment(), endpoint.spki(),
                    relay.spki(), approval.spki());
                if (attempt.handle == 0) { recovery.remove(id); fail(attempt); return; }
                callback.state(EnrollmentState.WAITING_FOR_DESKTOP);
                schedule(() -> pollEnrollment(attempt));
            } catch (Exception | LinkageError denied) { fail(attempt); }
            finally { Arrays.fill(code, (byte)0); }
        });
    }

    private void pollEnrollment(Attempt attempt) {
        if (closed.get() || pending != attempt) return;
        try {
            int status = nativePairingState(attempt.handle);
            if (status == 1) { schedule(() -> pollEnrollment(attempt)); return; }
            if (status != 2) { fail(attempt); return; }
            String host = nativePairingHostId(attempt.handle);
            if (!attempt.link.accepts(host)) { fail(attempt); return; }
            Desktop desktop = attempt.link.approved(host);
            if (!recovery.promote(attempt.link, desktop, store)) { fail(attempt); return; }
            paired.put(attempt.id, new Connection(desktop, attempt.handle, attempt.facade));
            pending = null;
            attempt.callback.approved(desktop);
        } catch (java.io.IOException | RuntimeException | LinkageError e) { fail(attempt); }
    }

    private void fail(Attempt attempt) {
        fail(attempt, EnrollmentState.UNAVAILABLE);
    }

    private void fail(Attempt attempt, EnrollmentState state) {
        if (attempt.dispatch.cancelled()) return;
        if (pending == attempt) cancelPending();
        if (!closed.get()) attempt.callback.state(state);
    }

    private EnrollmentState approvalKeyFailure() {
        android.hardware.biometrics.BiometricManager biometrics =
            activity.getSystemService(android.hardware.biometrics.BiometricManager.class);
        if (biometrics != null && biometrics.canAuthenticate(
                android.hardware.biometrics.BiometricManager.Authenticators.BIOMETRIC_STRONG)
                == android.hardware.biometrics.BiometricManager.BIOMETRIC_ERROR_NONE_ENROLLED)
            return EnrollmentState.BIOMETRICS_NOT_ENROLLED;
        return EnrollmentState.HARDWARE_UNAVAILABLE;
    }

    void restore(List<Desktop> candidates, IdentityProvider keys, Runnable completed) {
        restoreNextSavedDesktop(candidates.iterator(), keys, completed);
    }

    private void restoreNextSavedDesktop(java.util.Iterator<Desktop> candidates, IdentityProvider keys,
            Runnable completed) {
        if (closed.get()) return;
        executor.execute(() -> {
            if (closed.get()) return;
            if (candidates.hasNext()) {
                verifySavedDesktop(candidates.next(), keys);
                // Let the UI enqueue work for the verified desktop before the next verification.
                activity.runOnUiThread(() -> {
                    if (!activity.isDestroyed()) restoreNextSavedDesktop(candidates, keys, completed);
                });
                return;
            }
            restoreInterrupted(keys);
            activity.runOnUiThread(() -> {
                if (!closed.get() && !activity.isDestroyed()) completed.run();
            });
        });
    }

    void recheckSavedDesktop(Desktop desktop, IdentityProvider keys, Runnable completed) {
        if (closed.get()) return;
        executor.execute(() -> {
            if (closed.get()) return;
            try {
                if (!verified(desktop) && store.read().stream().anyMatch(row ->
                        row.localId.equals(desktop.localId) && row.hostId.equals(desktop.hostId)
                        && row.relay.equals(desktop.relay))) {
                    verifySavedDesktop(desktop, keys);
                }
            } catch (java.io.IOException ignored) {
                // An unreadable index does not authenticate this device.
            }
            activity.runOnUiThread(() -> {
                if (!closed.get() && !activity.isDestroyed()) completed.run();
            });
        });
    }

    private void verifySavedDesktop(Desktop desktop, IdentityProvider keys) {
        NativeKeystoreBridge facade = null;
        try {
            HardwareIdentity endpoint = keys.open(desktop.localId, HardwareIdentity.Usage.ENDPOINT);
            HardwareIdentity relay = keys.open(desktop.localId, HardwareIdentity.Usage.RELAY);
            HardwareIdentity approval = keys.open(desktop.localId, HardwareIdentity.Usage.APPROVAL);
            facade = new NativeKeystoreBridge(activity, desktop.localId, endpoint, relay, approval);
            String verified = nativeReadPairedHostId(facade, localId(desktop.localId),
                desktop.relay.toString(), endpoint.spki(), relay.spki(), approval.spki());
            if (!closed.get() && desktop.hostId.equals(verified)) {
                paired.putIfAbsent(desktop.localId, new Connection(desktop, 0, null));
                changed();
            }
        } catch (Exception | LinkageError denied) {
            // 未验签或本地硬件钥匙不匹配：不从 UI 元数据恢复。
        } finally {
            if (facade != null) facade.close();
        }
    }

    private void restoreInterrupted(IdentityProvider keys) {
        try {
            for (PairingRecoveryLink link : recovery.read()) {
                if (closed.get()) return;
                NativeKeystoreBridge facade = null;
                try {
                    HardwareIdentity endpoint = keys.open(link.id, HardwareIdentity.Usage.ENDPOINT);
                    HardwareIdentity relay = keys.open(link.id, HardwareIdentity.Usage.RELAY);
                    HardwareIdentity approval = keys.open(link.id, HardwareIdentity.Usage.APPROVAL);
                    facade = new NativeKeystoreBridge(activity, link.id, endpoint, relay, approval);
                    String verified = nativeReadPairedHostId(facade, localId(link.id), link.relay.toString(),
                        endpoint.spki(), relay.spki(), approval.spki());
                    if (!link.accepts(verified) || closed.get()) continue;
                    Desktop desktop = link.approved(verified);
                    if (!recovery.promote(link, desktop, store)) continue;
                    paired.putIfAbsent(link.id, new Connection(desktop, 0, null));
                    changed();
                } catch (Exception | LinkageError denied) {
                    // 提示记录不是权限；没有本机有效收据就不恢复。
                } finally {
                    if (facade != null) facade.close();
                }
            }
        } catch (java.io.IOException ignored) {
            // 既有设备仍由主索引恢复。
        }
    }

    boolean verified(Desktop desktop) {
        Connection connection = paired.get(desktop.localId);
        return connection != null && connection.desktop.hostId.equals(desktop.hostId) &&
            connection.desktop.relay.equals(desktop.relay);
    }

    @Override public State state(Desktop desktop) {
        Connection c = paired.get(desktop.localId);
        return verified(desktop) ? c.state : State.UNAVAILABLE;
    }

    @Override public List<Session> observerSessions(Desktop desktop) {
        Connection c = paired.get(desktop.localId);
        Session current = c == null ? null : c.snapshot;
        return verified(desktop) && current != null ? Collections.singletonList(current) :
            Collections.emptyList();
    }

    List<Offer> shareOffers(Desktop desktop) {
        Connection c = paired.get(desktop.localId);
        return c != null && verified(desktop) && c.state == State.SHARES_READY
            ? c.offers : Collections.emptyList();
    }

    static final class CatalogueRow {
        final String title;
        final String lifecycle;
        final String provider;
        final String project;
        final long activityMs;
        private final byte[] reference;
        private final byte[] historyReference;
        CatalogueRow(String title, String lifecycle, byte[] reference, byte[] historyReference,
                String provider, String project, long activityMs) {
            this.title = title;
            this.lifecycle = lifecycle;
            this.provider = provider;
            this.project = project;
            this.activityMs = activityMs;
            this.reference = reference;
            this.historyReference = historyReference;
        }
        boolean manageable() { return reference != null; }
        boolean readable() { return historyReference != null; }
    }

    List<CatalogueRow> catalogueRows(Desktop desktop) {
        Connection c = paired.get(desktop.localId);
        return c != null && verified(desktop) && c.state == State.CATALOGUE_READY
            ? c.catalogue : Collections.emptyList();
    }

    boolean ordinaryCatalogueReadFailed(Desktop desktop) {
        Connection c = paired.get(desktop.localId);
        return c != null && verified(desktop) && c.state == State.UNAVAILABLE && c.ordinaryCatalogueReadFailed;
    }

    boolean archiveCatalogue(Desktop desktop) {
        Connection c = paired.get(desktop.localId);
        return c != null && verified(desktop) && c.state == State.CATALOGUE_READY && c.archiveCatalogue;
    }

    boolean archiveCatalogueRequested(Desktop desktop) {
        Connection c = paired.get(desktop.localId);
        return c != null && verified(desktop) && c.archiveCatalogue;
    }

    enum ProjectReadState { IDLE, LOADING, READY, BUSY, PREPARING, UNAVAILABLE }
    private static final int PROJECT_PREPARING_RETRY_LIMIT = 2;

    static final class ProjectRow {
        final String alias;
        final List<String> providers;
        ProjectRow(String alias, List<String> providers) {
            this.alias = alias;
            this.providers = Collections.unmodifiableList(providers);
        }
    }

    private volatile boolean projectForeground;

    void projectForeground(boolean active) {
        projectForeground = active;
        if (!active && !closed.get()) executor.execute(() -> {
            for (Connection c : paired.values()) {
                if (c.readingProjects) finishProjectRead(c, ProjectReadState.IDLE);
                c.projects = Collections.emptyList();
                c.projectReadState = ProjectReadState.IDLE;
            }
        });
    }

    void afterProjectReset(Runnable ready) {
        if (!closed.get()) executor.execute(() -> activity.runOnUiThread(() -> {
            if (!closed.get() && !activity.isDestroyed()) ready.run();
        }));
    }

    boolean readingProjects(Desktop desktop) {
        Connection c = paired.get(desktop.localId);
        return c != null && c.readingProjects && verified(desktop);
    }

    ProjectReadState projectReadState(Desktop desktop) {
        Connection c = paired.get(desktop.localId);
        if (!projectForeground || c == null || !verified(desktop)) return ProjectReadState.UNAVAILABLE;
        if (c.state == State.LOADING_SHARES && !c.readingProjects && c.projectReadState != ProjectReadState.READY)
            return ProjectReadState.LOADING;
        return c.projectReadState;
    }

    List<ProjectRow> projectRows(Desktop desktop) {
        Connection c = paired.get(desktop.localId);
        return projectForeground && c != null && verified(desktop) && c.projectReadState == ProjectReadState.READY
            ? c.projects : Collections.emptyList();
    }

    void loadProjects(Desktop desktop, IdentityProvider keys) {
        loadProjects(desktop, keys, null);
    }

    void loadProjects(Desktop desktop, IdentityProvider keys, Runnable busy) {
        Connection c = paired.get(desktop.localId);
        if (!projectForeground || closed.get() || c == null || !verified(desktop)) return;
        executor.execute(() -> {
            if (!projectForeground || closed.get() || paired.get(desktop.localId) != c || !verified(desktop)) return;
            if (c.share != 0 || c.observer != 0) {
                if (!c.readingProjects && c.projectReadState != ProjectReadState.READY) {
                    c.projectReadState = ProjectReadState.BUSY;
                    changed();
                }
                if (busy != null) activity.runOnUiThread(busy);
                return;
            }
            c.projects = Collections.emptyList();
            c.readingProjects = true;
            c.projectReadState = ProjectReadState.LOADING;
            c.projectKeys = keys;
            c.projectPrepareRetries = 0;
            changed();
            startProjectRead(c, desktop);
        });
    }

    private void startProjectRead(Connection c, Desktop desktop) {
        if (!projectForeground || closed.get() || paired.get(desktop.localId) != c || !verified(desktop)) {
            finishProjectRead(c, ProjectReadState.IDLE);
            return;
        }
        try {
            IdentityProvider keys = c.projectKeys;
            HardwareIdentity endpoint = keys.open(desktop.localId, HardwareIdentity.Usage.ENDPOINT);
            HardwareIdentity relay = keys.open(desktop.localId, HardwareIdentity.Usage.RELAY);
            HardwareIdentity approval = keys.open(desktop.localId, HardwareIdentity.Usage.APPROVAL);
            c.shareFacade = new NativeKeystoreBridge(activity, desktop.localId, endpoint, relay, approval);
            c.share = nativeLoadProjects(c.shareFacade, localId(desktop.localId),
                desktop.relay.toString(), endpoint.spki(), relay.spki(), approval.spki());
            if (c.share == 0 || closed.get()) { finishProjectRead(c, ProjectReadState.UNAVAILABLE); return; }
            long exact = c.share;
            schedule(() -> pollProjects(c, exact));
        } catch (Exception | LinkageError denied) {
            finishProjectRead(c, ProjectReadState.UNAVAILABLE);
        }
    }

    void clearProjects(Desktop desktop) {
        Connection c = paired.get(desktop.localId);
        if (closed.get() || c == null || !verified(desktop)) return;
        executor.execute(() -> {
            if (c.readingProjects) finishProjectRead(c, ProjectReadState.IDLE);
            else {
                c.projects = Collections.emptyList();
                c.projectReadState = ProjectReadState.IDLE;
                changed();
            }
        });
    }

    private void pollProjects(Connection c, long owner) {
        if (closed.get() || !c.readingProjects || owner == 0 || c.share != owner) return;
        try {
            switch (nativeShareState(owner)) {
                case 1:
                    schedule(() -> pollProjects(c, owner));
                    return;
                case 6:
                    if (!c.archiveCatalogue || c.state != State.CATALOGUE_READY) {
                        c.catalogue = parseCatalogue(nativeCatalogueRows(owner));
                        c.archiveCatalogue = false;
                        c.state = State.CATALOGUE_READY;
                    }
                    // The same response contains an authenticated project view.
                case 11:
                    if (!projectForeground) { finishProjectRead(c, ProjectReadState.IDLE); return; }
                    c.projects = parseProjectRows(nativeProjectRows(owner));
                    finishProjectRead(c, ProjectReadState.READY);
                    return;
                case 10:
                    if (!projectForeground) finishProjectRead(c, ProjectReadState.IDLE);
                    else if (c.projectPrepareRetries < PROJECT_PREPARING_RETRY_LIMIT) retryProjectRead(c);
                    else finishProjectRead(c, ProjectReadState.PREPARING);
                    return;
                default:
                    finishProjectRead(c, ProjectReadState.UNAVAILABLE);
            }
        } catch (Exception | LinkageError denied) {
            if (c.readingProjects) finishProjectRead(c, ProjectReadState.UNAVAILABLE);
        }
    }

    private void retryProjectRead(Connection c) {
        c.projectPrepareRetries++;
        // 新读取必须独立验证，而且只能在此前的读取释放后开始。
        retireProjectRead(c);
        startProjectRead(c, c.desktop);
    }

    private void retireProjectRead(Connection c) {
        long owner = c.share;
        NativeKeystoreBridge facade = c.shareFacade;
        c.share = 0;
        c.shareFacade = null;
        try { if (owner != 0) nativeCancelShares(owner); }
        finally { if (facade != null) facade.close(); }
    }

    private void finishProjectRead(Connection c, ProjectReadState terminal) {
        c.readingProjects = false;
        c.projectKeys = null;
        try {
            retireProjectRead(c);
        } catch (LinkageError ignored) {
            terminal = ProjectReadState.UNAVAILABLE;
        } finally {
            if (terminal != ProjectReadState.READY) c.projects = Collections.emptyList();
            c.projectReadState = terminal;
            changed();
        }
    }

    static List<ProjectRow> parseProjectRows(String input) throws org.json.JSONException {
        if (input == null || input.length() > 16384 ||
            input.getBytes(java.nio.charset.StandardCharsets.UTF_8).length > 16384)
            throw new org.json.JSONException("Invalid project snapshot");
        org.json.JSONObject snapshot = new org.json.JSONObject(input);
        if (snapshot.length() != 2 || !Integer.valueOf(1).equals(snapshot.get("version")))
            throw new org.json.JSONException("Invalid project snapshot version");
        org.json.JSONArray items = snapshot.getJSONArray("projects");
        if (items.length() > 64) throw new org.json.JSONException("Too many projects");
        List<ProjectRow> rows = new java.util.ArrayList<>();
        for (int i = 0; i < items.length(); i++) {
            org.json.JSONObject item = items.getJSONObject(i);
            Object alias = item.get("alias");
            if (item.length() != 2 || !(alias instanceof String) || !validProjectAlias((String)alias))
                throw new org.json.JSONException("Invalid project alias");
            org.json.JSONArray values = item.getJSONArray("providers");
            if (values.length() < 1 || values.length() > 3)
                throw new org.json.JSONException("Invalid project providers");
            List<String> providers = new java.util.ArrayList<>();
            for (int j = 0; j < values.length(); j++) {
                Object value = values.get(j);
                if (!("claude".equals(value) || "codex".equals(value) || "opencode".equals(value))
                    || providers.contains(value))
                    throw new org.json.JSONException("Invalid project provider");
                providers.add((String)value);
            }
            rows.add(new ProjectRow((String)alias, providers));
        }
        return Collections.unmodifiableList(rows);
    }

    private static boolean validProjectAlias(String alias) {
        if (alias.isEmpty() || ".".equals(alias) || "..".equals(alias) ||
            alias.getBytes(java.nio.charset.StandardCharsets.UTF_8).length > 96) return false;
        int start = alias.codePointAt(0);
        int end = alias.codePointBefore(alias.length());
        if (Character.isWhitespace(start) || Character.isWhitespace(end) ||
            Character.isSpaceChar(start) || Character.isSpaceChar(end)) return false;
        for (int i = 0; i < alias.length(); ) {
            int ch = alias.codePointAt(i);
            if (Character.isISOControl(ch) || (ch >= 0xd800 && ch <= 0xdfff) ||
                ch == '/' || ch == '\\' || ch == ':' || ch == 0x200e || ch == 0x200f ||
                (ch >= 0x202a && ch <= 0x202e) || (ch >= 0x2066 && ch <= 0x2069)) return false;
            i += Character.charCount(ch);
        }
        return true;
    }

    void loadShares(Desktop desktop, IdentityProvider keys) { loadShares(desktop, keys, false); }

    void reloadForegroundCatalogue(Desktop desktop, IdentityProvider keys, java.util.function.BooleanSupplier epoch) {
        loadShares(desktop, keys, false, false, null, null, null, epoch, null, false);
    }

    void loadOrdinaryAutomatically(Desktop desktop, IdentityProvider keys, java.util.function.BooleanSupplier epoch) {
        loadShares(desktop, keys, false, false, null, null, null, epoch, null, true);
    }

    void loadManagement(Desktop desktop, IdentityProvider keys) { loadShares(desktop, keys, false, true, null); }

    void manageCatalogueRow(Desktop desktop, IdentityProvider keys, CatalogueRow row) {
        if (row.manageable()) loadShares(desktop, keys, false, true, row);
    }

    void executeCatalogueAction(Desktop desktop, IdentityProvider keys,
            CatalogueRow row, MobileSessionActions action, String title, Runnable notDispatched) {
        boolean open = "open".equals(row.lifecycle);
        boolean closedRow = "closed".equals(row.lifecycle);
        if (!row.manageable() || !(open || closedRow)
            || !((action == MobileSessionActions.RENAME && title != null)
                || (open && (action == MobileSessionActions.CONTINUE_WRITABLE || action == MobileSessionActions.CLOSE))
                || (closedRow && (action == MobileSessionActions.RESUME_CLOSED || action == MobileSessionActions.ARCHIVE)))) return;
        loadShares(desktop, keys, false, true, row, action, title, null, notDispatched, false);
    }

    void loadArchivedManagement(Desktop desktop, IdentityProvider keys) { loadShares(desktop, keys, true, true, null); }

    boolean managementArchived(Desktop desktop) {
        Connection c = paired.get(desktop.localId);
        return c != null && verified(desktop) && c.management && c.archiveCatalogue;
    }

    void loadShares(Desktop desktop, IdentityProvider keys, boolean archived) {
        loadShares(desktop, keys, archived, false, null);
    }

    private void loadShares(Desktop desktop, IdentityProvider keys, boolean archived, boolean management, CatalogueRow picked) {
        loadShares(desktop, keys, archived, management, picked, null, null);
    }

    private void loadShares(Desktop desktop, IdentityProvider keys, boolean archived, boolean management,
            CatalogueRow picked, MobileSessionActions direct, String title) {
        loadShares(desktop, keys, archived, management, picked, direct, title, null, null, false);
    }

    private void loadShares(Desktop desktop, IdentityProvider keys, boolean archived, boolean management,
            CatalogueRow picked, MobileSessionActions direct, String title,
            java.util.function.BooleanSupplier foreground, Runnable notDispatched, boolean automaticOrdinary) {
        Connection c = paired.get(desktop.localId);
        if (closed.get() || c == null || !verified(desktop)) return;
        executor.execute(() -> {
            if (closed.get()) return;
            if (picked == null && (c.share != 0 || c.observer != 0)) return;
            if (foreground != null) {
                if (!foreground.getAsBoolean() || paired.get(desktop.localId) != c || !verified(desktop)
                        || c.archiveCatalogue || c.readingProjects) return;
                State current = c.state;
                if (automaticOrdinary ? current != State.DISCONNECTED && current != State.UNAVAILABLE
                        && current != State.CATALOGUE_PREPARING : current != State.CATALOGUE_READY) return;
            }
            if (picked != null && (paired.get(desktop.localId) != c || !verified(desktop)
                    || c.share != 0 || c.observer != 0 || c.state != State.CATALOGUE_READY
                    || !c.catalogue.contains(picked))) {
                if (notDispatched != null) activity.runOnUiThread(notDispatched);
                return;
            }
            c.requestedManagementReference = picked == null ? null : picked.reference;
            c.catalogueActionNotDispatched = notDispatched;
            c.controlContext = picked == null ? "" : controlContext(picked.project, picked.provider);
            c.requestedCatalogueAction = direct;
            c.requestedCatalogueLifecycle = picked == null || direct == null ? null : picked.lifecycle;
            c.requestedCatalogueTitle = title;
            c.targetSheetPending.set(false);
            c.archiveCatalogue = archived;
            c.management = management;
            c.refreshAfterManagement = management ? keys : null;
            c.managementOutcome = 0;
            c.state = State.LOADING_SHARES;
            changed();
            try {
                HardwareIdentity endpoint = keys.open(desktop.localId, HardwareIdentity.Usage.ENDPOINT);
                HardwareIdentity relay = keys.open(desktop.localId, HardwareIdentity.Usage.RELAY);
                HardwareIdentity approval = keys.open(desktop.localId, HardwareIdentity.Usage.APPROVAL);
                c.shareFacade = new NativeKeystoreBridge(activity, desktop.localId, endpoint, relay, approval);
                byte[] local = localId(desktop.localId);
                String origin = desktop.relay.toString();
                if (!archived && !management) c.shareFacade.onCatalogueChanged(owner -> {
                    if (!closed.get()) executor.execute(() -> {
                        if (paired.get(desktop.localId) == c) pollShares(c, owner, false);
                    });
                });
                c.share = management
                    ? nativeLoadManagementList(c.shareFacade, local, origin, endpoint.spki(), relay.spki(), approval.spki(), archived)
                    : archived ? nativeLoadArchivedShares(c.shareFacade, local, origin, endpoint.spki(), relay.spki(), approval.spki())
                    : nativeLoadShares(c.shareFacade, local, origin, endpoint.spki(), relay.spki(), approval.spki());
                if (c.share == 0 || closed.get()) { stopObserver(c, State.UNAVAILABLE); return; }
                long owner = c.share;
                schedule(() -> pollShares(c, owner));
            } catch (Exception | LinkageError denied) { stopObserver(c, State.UNAVAILABLE); }
        });
    }

    void chooseShare(Desktop desktop, Offer offer) {
        Connection c = paired.get(desktop.localId);
        if (closed.get() || c == null || !verified(desktop)) return;
        executor.execute(() -> {
            if (closed.get() || c.state != State.SHARES_READY || c.share != offer.owner ||
                !c.offers.contains(offer)) return;
            try {
                if (!nativeChooseShare(offer.owner, offer.id)) {
                    stopObserver(c, State.UNAVAILABLE);
                    return;
                }
                c.selectedOffer = offer;
                c.offers = Collections.emptyList();
                c.state = State.AWAITING_OBSERVER;
                changed();
            } catch (RuntimeException | LinkageError e) { stopObserver(c, State.UNAVAILABLE); }
        });
    }

    static final int HISTORY_PAGE_SIZE = 32;

    static final class HistoryMessage {
        final boolean assistant, truncated;
        final String text;
        HistoryMessage(boolean assistant, String text, boolean truncated) {
            this.assistant = assistant; this.text = text; this.truncated = truncated;
        }
    }

    static final class HistoryPage {
        final List<HistoryMessage> messages;
        final boolean hasMore;
        HistoryPage(List<HistoryMessage> messages, boolean hasMore) {
            this.messages = Collections.unmodifiableList(messages);
            this.hasMore = hasMore;
        }
    }

    static final class DialogueSnapshot {
        final int offset;
        final HistoryPage page;
        DialogueSnapshot(int offset, HistoryPage page) { this.offset = offset; this.page = page; }
    }

    private static DialogueSnapshot parseDialogue(String input) throws org.json.JSONException {
        if (input.length() > 16_384) throw new org.json.JSONException("Dialogue frame too large");
        org.json.JSONObject wire = new org.json.JSONObject(input);
        Object offset = wire.get("offset"), messages = wire.get("messages"), more = wire.get("has_more");
        if (wire.length() != 3 || !(offset instanceof Integer) || !(more instanceof Boolean))
            throw new org.json.JSONException("Invalid dialogue frame");
        int pageOffset = (int) offset;
        if (pageOffset < 0 || pageOffset > 100_000 || pageOffset % HISTORY_PAGE_SIZE != 0)
            throw new org.json.JSONException("Invalid dialogue offset");
        if (messages == org.json.JSONObject.NULL) {
            if ((boolean) more) throw new org.json.JSONException("Invalid unavailable dialogue");
            return new DialogueSnapshot(pageOffset, null);
        }
        if (!(messages instanceof org.json.JSONArray)) throw new org.json.JSONException("Invalid dialogue");
        org.json.JSONArray rows = (org.json.JSONArray) messages;
        return new DialogueSnapshot(pageOffset, parseHistoryMessages(rows, (boolean) more));
    }

    private static HistoryPage parseHistory(String input) throws org.json.JSONException {
        if (input == null || input.length() > 272 * 1024)
            throw new org.json.JSONException("Invalid transcript");
        org.json.JSONObject root = new org.json.JSONObject(input);
        org.json.JSONArray rows = root.getJSONArray("messages");
        Object more = root.get("has_more");
        if (root.length() != 2 || !(more instanceof Boolean))
            throw new org.json.JSONException("Invalid transcript");
        return parseHistoryMessages(rows, (boolean) more);
    }

    private static HistoryPage parseHistoryMessages(org.json.JSONArray rows, boolean more)
            throws org.json.JSONException {
        if (rows.length() > HISTORY_PAGE_SIZE) throw new org.json.JSONException("Invalid transcript");
        List<HistoryMessage> messages = new java.util.ArrayList<>();
        for (int i = 0; i < rows.length(); i++) {
            org.json.JSONObject row = rows.getJSONObject(i);
            Object role = row.get("assistant"), text = row.get("text"), truncated = row.get("truncated");
            if (row.length() != 3 || !(role instanceof Boolean) || !(text instanceof String)
                || !(truncated instanceof Boolean) ||
                ((String)text).getBytes(java.nio.charset.StandardCharsets.UTF_8).length > 4096 ||
                ((String)text).codePoints().anyMatch(ch -> Character.isISOControl(ch) && ch != 10 && ch != 9))
                throw new org.json.JSONException("Invalid message");
            messages.add(new HistoryMessage((boolean)role, (String)text, (boolean)truncated));
        }
        return new HistoryPage(messages, more);
    }

    void readHistory(Desktop desktop, IdentityProvider keys, CatalogueRow row, int offset,
            java.util.function.Consumer<HistoryPage> completion) {
        Connection c = paired.get(desktop.localId);
        if (closed.get()) return;
        executor.execute(() -> {
            if (c == null || !verified(desktop) || paired.get(desktop.localId) != c
                || c.state != State.CATALOGUE_READY || !row.readable() ||
                c.catalogue.stream().noneMatch(candidate -> candidate.historyReference != null &&
                    java.security.MessageDigest.isEqual(candidate.historyReference, row.historyReference)) ||
                c.share != 0 || c.observer != 0) {
                postHistory(completion, null);
                return;
            }
            c.readingHistory = true;
            try {
                HardwareIdentity endpoint = keys.open(desktop.localId, HardwareIdentity.Usage.ENDPOINT);
                HardwareIdentity relay = keys.open(desktop.localId, HardwareIdentity.Usage.RELAY);
                HardwareIdentity approval = keys.open(desktop.localId, HardwareIdentity.Usage.APPROVAL);
                c.shareFacade = new NativeKeystoreBridge(activity, desktop.localId, endpoint, relay, approval);
                c.share = nativeLoadHistory(c.shareFacade, localId(desktop.localId),
                    desktop.relay.toString(), endpoint.spki(), relay.spki(), approval.spki(),
                    row.historyReference, offset);
                if (c.share == 0 || closed.get()) { closeHistory(c); postHistory(completion, null); return; }
                long owner = c.share;
                scheduleHistoryPoll(c, owner, completion, 0);
            } catch (Exception | LinkageError denied) {
                closeHistory(c);
                postHistory(completion, null);
            }
        });
    }

    void cancelHistory(Desktop desktop) {
        Connection c = paired.get(desktop.localId);
        if (c != null && !closed.get()) executor.execute(() -> closeHistory(c));
    }

    private void scheduleHistoryPoll(Connection c, long owner,
            java.util.function.Consumer<HistoryPage> completion, int fastPollsDone) {
        if (closed.get()) return;
        int remaining = FAST_HISTORY_POLLS - fastPollsDone;
        Runnable poll = () -> pollHistory(c, owner, completion, remaining > 0 ? fastPollsDone + 1 : fastPollsDone);
        if (remaining > 0) executor.schedule(poll, FAST_HISTORY_POLL_MS, TimeUnit.MILLISECONDS);
        else schedule(poll);
    }

    private void pollHistory(Connection c, long owner,
            java.util.function.Consumer<HistoryPage> completion, int fastPollsDone) {
        if (closed.get()) return;
        if (!c.readingHistory || c.share != owner || !verified(c.desktop)) {
            postHistory(completion, null);
            return;
        }
        HistoryPage page = null;
        try {
            int state = nativeShareState(owner);
            if (state == 1 || state == 4) {
                scheduleHistoryPoll(c, owner, completion, fastPollsDone);
                return;
            }
            if (state == 13) page = parseHistory(nativeHistoryPage(owner));
        } catch (Exception | LinkageError ignored) { }
        closeHistory(c);
        postHistory(completion, page);
    }

    private void closeHistory(Connection c) {
        if (!c.readingHistory) return;
        c.readingHistory = false;
        long owner = c.share;
        NativeKeystoreBridge facade = c.shareFacade;
        c.share = 0;
        c.shareFacade = null;
        try {
            if (owner != 0) nativeCancelShares(owner);
        } finally {
            if (facade != null) facade.close();
        }
    }

    private void postHistory(java.util.function.Consumer<HistoryPage> completion, HistoryPage page) {
        activity.runOnUiThread(() -> {
            if (!closed.get() && !activity.isDestroyed()) completion.accept(page);
        });
    }

    static final class LaunchChoice {
        final String project;
        final String provider;
        final String profile;
        private final String reference;
        LaunchChoice(String project, String provider, String profile, String reference) {
            this.project = project; this.provider = provider; this.profile = profile; this.reference = reference;
        }
        String label() {
            return project + " · " + (provider.equals("codex") ? "Codex" : provider.equals("claude") ? "Claude" : "OpenCode") + " · " + profile;
        }
    }

    boolean canLaunch(Desktop desktop) {
        Connection c = paired.get(desktop.localId);
        return c != null && verified(desktop) && c.workbench && c.state == State.CATALOGUE_READY;
    }

    boolean isLaunching(Desktop desktop) {
        Connection c = paired.get(desktop.localId);
        return c != null && verified(desktop) && c.launching;
    }

    List<LaunchChoice> launchChoices(Desktop desktop) {
        Connection c = paired.get(desktop.localId);
        return c != null && verified(desktop) && c.state == State.LAUNCH_READY
            ? c.launchChoices : Collections.emptyList();
    }

    void loadSessionLauncher(Desktop desktop, IdentityProvider keys) {
        Connection c = paired.get(desktop.localId);
        if (closed.get() || !canLaunch(desktop)) return;
        executor.execute(() -> {
            if (closed.get() || !canLaunch(desktop) || c.share != 0 || c.observer != 0) return;
            c.launching = true;
            c.refreshAfterManagement = keys;
            c.archiveCatalogue = false;
            c.managementOutcome = 0;
            c.state = State.LOADING_SHARES;
            changed();
            try {
                HardwareIdentity endpoint = keys.open(desktop.localId, HardwareIdentity.Usage.ENDPOINT);
                HardwareIdentity relay = keys.open(desktop.localId, HardwareIdentity.Usage.RELAY);
                HardwareIdentity approval = keys.open(desktop.localId, HardwareIdentity.Usage.APPROVAL);
                c.shareFacade = new NativeKeystoreBridge(activity, desktop.localId, endpoint, relay, approval);
                c.share = nativeLoadLaunchChoices(c.shareFacade, localId(desktop.localId),
                    desktop.relay.toString(), endpoint.spki(), relay.spki(), approval.spki());
                if (c.share == 0 || closed.get()) { stopObserver(c, State.UNAVAILABLE); return; }
                long owner = c.share;
                schedule(() -> pollShares(c, owner));
            } catch (Exception | LinkageError denied) { stopObserver(c, State.UNAVAILABLE); }
        });
    }

    void chooseLaunch(Desktop desktop, LaunchChoice choice) {
        Connection c = paired.get(desktop.localId);
        if (closed.get() || c == null || !verified(desktop)) return;
        executor.execute(() -> {
            if (closed.get() || c.state != State.LAUNCH_READY || c.share == 0
                || !c.launchChoices.contains(choice)) return;
            try {
                if (!nativeChooseShare(c.share, choice.reference)) return;
                c.selectedOffer = new Offer(c.share, "", choice.profile, Role.CONTROLLER);
                c.controlContext = controlContext(choice.project, choice.provider);
                c.requestedControl = true;
                c.managementOutcome = 3; // If the response is lost, the selected launch is not retried.
                c.launchChoices = Collections.emptyList();
                c.state = State.MANAGEMENT_WAITING;
                changed();
            } catch (RuntimeException | LinkageError e) { stopObserver(c, State.UNAVAILABLE); }
        });
    }

    private static List<LaunchChoice> parseLaunchChoices(String input) throws org.json.JSONException {
        if (input == null || input.length() > 32768) throw new org.json.JSONException("Invalid launch choices");
        org.json.JSONArray items = new org.json.JSONArray(input);
        if (items.length() > 96) throw new org.json.JSONException("Too many launch choices");
        List<LaunchChoice> result = new java.util.ArrayList<>();
        java.util.Set<String> distinct = new java.util.HashSet<>();
        for (int i = 0; i < items.length(); i++) {
            org.json.JSONObject item = items.getJSONObject(i);
            String project = item.getString("project");
            String provider = item.getString("provider");
            String profile = item.getString("profile");
            org.json.JSONArray raw = item.getJSONArray("reference");
            if (item.length() != 4 || !SessionDisplayTitle.valid(project) || !SessionDisplayTitle.valid(profile)
                || !(provider.equals("codex") || provider.equals("claude") || provider.equals("opencode"))
                || raw.length() != 16) throw new org.json.JSONException("Invalid launch choice");
            final char[] digits = "0123456789abcdef".toCharArray();
            StringBuilder hex = new StringBuilder(32);
            int bits = 0;
            for (int j = 0; j < 16; j++) {
                Object value = raw.get(j);
                if (!(value instanceof Integer) || (int)value < 0 || (int)value > 255)
                    throw new org.json.JSONException("Invalid launch reference");
                int b = (int)value;
                bits |= b;
                hex.append(digits[b >>> 4]).append(digits[b & 15]);
            }
            String id = hex.toString();
            if (bits == 0 || !distinct.add(id)) throw new org.json.JSONException("Invalid launch reference");
            result.add(new LaunchChoice(project, provider, profile, id));
        }
        return Collections.unmodifiableList(result);
    }

    static final class ManagementItem {
        final String title;
        final boolean archived;
        final String lifecycle;
        private final byte[] reference;
        ManagementItem(String title, boolean archived, String lifecycle, byte[] reference) {
            this.title = title; this.archived = archived; this.lifecycle = lifecycle; this.reference = reference;
        }
    }

    List<ManagementItem> managementRows(Desktop desktop) {
        Connection c = paired.get(desktop.localId);
        return c != null && verified(desktop) && c.state == State.MANAGEMENT_READY
            ? c.managementRows : Collections.emptyList();
    }

    ManagementItem takeRequestedManagementRow(Desktop desktop) {
        Connection c = paired.get(desktop.localId);
        if (c == null || !verified(desktop) || c.state != State.MANAGEMENT_READY
            || !c.targetSheetPending.compareAndSet(true, false)) return null;
        List<ManagementItem> rows = c.managementRows;
        return rows.size() == 1 ? rows.get(0) : null;
    }

    int managementOutcome(Desktop desktop) {
        Connection c = paired.get(desktop.localId);
        return c != null && verified(desktop) ? c.managementOutcome : 0;
    }

    void renameManagement(Desktop desktop, ManagementItem item, String title) {
        if (item.archived) return;
        submitManagedMetadata(desktop, item, "rename", title);
    }

    void changeManagementArchive(Desktop desktop, ManagementItem item) {
        if ("open".equals(item.lifecycle)) return;
        submitManagedMetadata(desktop, item, item.archived ? "restore" : "archive", null);
    }

    void closeManagementRun(Desktop desktop, ManagementItem item) {
        if (item.archived || !"open".equals(item.lifecycle)) return;
        submitManagedMetadata(desktop, item, "close", null);
    }

    boolean canControlManagement(Desktop desktop, ManagementItem item) {
        Connection c = paired.get(desktop.localId);
        return c != null && verified(desktop) && c.state == State.MANAGEMENT_READY
            && c.requestedManagementReference != null && c.managementRows.contains(item)
            && !item.archived && "open".equals(item.lifecycle)
            && java.security.MessageDigest.isEqual(item.reference, c.requestedManagementReference);
    }

    private boolean canResumeManagement(Connection c, ManagementItem item) {
        return verified(c.desktop) && c.state == State.MANAGEMENT_READY && !item.archived
            && "closed".equals(item.lifecycle) && c.requestedManagementReference != null
            && c.managementRows.contains(item)
            && java.security.MessageDigest.isEqual(item.reference, c.requestedManagementReference);
    }

    void controlManagementRun(Desktop desktop, ManagementItem item) {
        if (canControlManagement(desktop, item)) submitManagedMetadata(desktop, item, "control", null);
    }

    boolean takeAutoOpenControl(Desktop desktop) {
        Connection c = paired.get(desktop.localId);
        long handle = controlHandle(desktop);
        return c != null && handle != 0 && c.autoOpenControl.compareAndSet(handle, 0);
    }

    void reconnectManagementRun(Desktop desktop, ManagementItem item) {
        if (item.archived || !"open".equals(item.lifecycle)) return;
        submitManagedMetadata(desktop, item, "reconnect", null);
    }

    String managementProjection(Desktop desktop) {
        Connection c = paired.get(desktop.localId);
        return c != null && verified(desktop) && c.state == State.MANAGEMENT_VIEWING
            ? c.managementProjection : null;
    }

    void stopManagementViews() {
        if (closed.get()) return;
        executor.execute(() -> {
            for (Connection c : paired.values())
                if (c.management || c.launching || c.requestedProjection)
                    stopObserver(c, State.DISCONNECTED);
        });
    }

    private void submitManagedMetadata(Desktop desktop, ManagementItem item, String kind, String title) {
        Connection c = paired.get(desktop.localId);
        if (closed.get() || c == null || !verified(desktop)) return;
        executor.execute(() -> {
            if (closed.get() || c.state != State.MANAGEMENT_READY || c.share == 0 ||
                !c.managementRows.contains(item) || ("control".equals(kind) && !canControlManagement(desktop, item)) ||
                ("resume".equals(kind) && !canResumeManagement(c, item))) return;
            try {
                org.json.JSONObject body = new org.json.JSONObject().put("action", kind);
                if (title != null) body.put("title", title);
                byte[] action = body.toString().getBytes(java.nio.charset.StandardCharsets.UTF_8);
                if (!nativeSubmitManagement(c.share, item.reference, action)) {
                    finishUndispatchedManagement(c);
                    return;
                }
                c.requestedProjection = "reconnect".equals(kind);
                c.requestedControl = "control".equals(kind) || "resume".equals(kind);
                if (c.requestedControl) c.selectedOffer = new Offer(c.share, "", item.title, Role.CONTROLLER);
                c.managementOutcome = c.requestedProjection ? 0 : 3;
                c.managementRows = Collections.emptyList();
                c.state = State.MANAGEMENT_WAITING;
                changed();
            } catch (Exception | LinkageError denied) { stopObserver(c, State.UNAVAILABLE); }
        });
    }

    private void finishUndispatchedManagement(Connection c) {
        Runnable callback = c.catalogueActionNotDispatched;
        c.managementOutcome = MobileManagementReceipt.SELECTION_CHANGED;
        stopObserver(c, State.DISCONNECTED);
        if (callback != null) activity.runOnUiThread(callback);
    }

    private static List<ManagementItem> parseManagementRows(String input) throws org.json.JSONException {
        if (input == null || input.length() > 524288) throw new org.json.JSONException("Invalid management rows");
        org.json.JSONArray items = new org.json.JSONArray(input);
        if (items.length() > 512) throw new org.json.JSONException("Too many management rows");
        List<ManagementItem> rows = new java.util.ArrayList<>();
        for (int i = 0; i < items.length(); ++i) {
            org.json.JSONObject item = items.getJSONObject(i);
            String title = item.getString("title");
            String lifecycle = item.getString("lifecycle");
            boolean archived = item.getBoolean("archived");
            org.json.JSONArray bytes = item.getJSONArray("reference");
            if (item.length() != 4 || !SessionDisplayTitle.valid(title)
                || !("open".equals(lifecycle) || "closed".equals(lifecycle)) ||
                archived && "open".equals(lifecycle) || bytes.length() != 32)
                throw new org.json.JSONException("Invalid management row");
            byte[] reference = new byte[32];
            for (int j = 0; j < 32; ++j) {
                int value = bytes.getInt(j);
                if (value < 0 || value > 255) throw new org.json.JSONException("Invalid reference");
                reference[j] = (byte) value;
            }
            rows.add(new ManagementItem(title, archived, lifecycle, reference));
        }
        return Collections.unmodifiableList(rows);
    }

    private void pollShares(Connection c, long owner) {
        pollShares(c, owner, true);
    }

    private void pollShares(Connection c, long owner, boolean continuePolling) {
        if (closed.get() || owner == 0 || c.share != owner || c.observer != 0) return;
        try {
            switch (nativeShareState(owner)) {
                case 1:
                    break;
                case 2:
                    if (c.state != State.SHARES_READY) {
                        c.offers = parseOffers(owner, nativeShareOffers(owner));
                        c.state = State.SHARES_READY;
                        changed();
                    }
                    break;
                case 8:
                    if (!c.management) { stopObserver(c, State.UNAVAILABLE); return; }
                    if (c.state != State.MANAGEMENT_READY) {
                        List<ManagementItem> rows = parseManagementRows(nativeManagementRows(owner));
                        if (rows.stream().anyMatch(row -> row.archived != c.archiveCatalogue)) {
                            stopObserver(c, State.UNAVAILABLE); return;
                        }
                        byte[] expected = c.requestedManagementReference;
                        if (expected != null) {
                            List<ManagementItem> exact = new java.util.ArrayList<>();
                            for (ManagementItem row : rows)
                                if (java.security.MessageDigest.isEqual(row.reference, expected)) exact.add(row);
                            if (exact.size() != 1) {
                                finishUndispatchedManagement(c);
                                return;
                            }
                            rows = Collections.unmodifiableList(exact);
                            c.targetSheetPending.set(c.requestedCatalogueAction == null);
                        }
                        c.managementRows = rows;
                        c.state = State.MANAGEMENT_READY;
                        MobileSessionActions direct = c.requestedCatalogueAction;
                        String title = c.requestedCatalogueTitle;
                        String expectedLifecycle = c.requestedCatalogueLifecycle;
                        c.requestedCatalogueAction = null;
                        c.requestedCatalogueTitle = null;
                        c.requestedCatalogueLifecycle = null;
                        if (direct != null) {
                            if (rows.size() != 1 || rows.get(0).archived
                                || !java.util.Objects.equals(expectedLifecycle, rows.get(0).lifecycle)) {
                                finishUndispatchedManagement(c);
                                return;
                            }
                            String kind = direct == MobileSessionActions.RESUME_CLOSED ? "resume"
                                : direct == MobileSessionActions.CONTINUE_WRITABLE ? "control"
                                : direct == MobileSessionActions.CLOSE ? "close"
                                : direct == MobileSessionActions.ARCHIVE ? "archive" : "rename";
                            submitManagedMetadata(c.desktop, rows.get(0), kind, title);
                        } else changed();
                    }
                    break;
                case 12:
                    if (!c.launching) { stopObserver(c, State.UNAVAILABLE); return; }
                    if (c.state != State.LAUNCH_READY) {
                        c.launchChoices = parseLaunchChoices(nativeLaunchChoices(owner));
                        c.state = State.LAUNCH_READY;
                        changed();
                    }
                    break;
                case 9:
                    if (!c.management || !c.requestedProjection) {
                        stopObserver(c, State.UNAVAILABLE); return;
                    }
                    String view = nativeManagementProjection(owner);
                    if (view != null && !view.equals(c.managementProjection)) {
                        boolean first = c.state != State.MANAGEMENT_VIEWING;
                        c.managementProjection = view;
                        c.state = State.MANAGEMENT_VIEWING;
                        if (first) changed();
                        else activity.runOnUiThread(() -> {
                            if (!closed.get() && !activity.isDestroyed())
                                onProjectionChanged.accept(c.desktop);
                        });
                    }
                    break;
                case 7:
                    if (!c.management && !c.launching) { stopObserver(c, State.UNAVAILABLE); return; }
                    int outcome = nativeManagementOutcome(owner);
                    c.managementOutcome = c.requestedProjection ? 0 : (outcome >= 1 && outcome <= 3 ? outcome : 3);
                    IdentityProvider refresh = c.managementOutcome == 1 ? c.refreshAfterManagement : null;
                    boolean archived = c.archiveCatalogue;
                    stopObserver(c, State.DISCONNECTED);
                    // Re-read the affected list after a confirmed action; never replay it.
                    if (refresh != null) schedule(() -> {
                        if (paired.get(c.desktop.localId) == c && c.state == State.DISCONNECTED)
                            loadShares(c.desktop, refresh, archived);
                    });
                    return;
                case 4:
                    if (c.management || c.launching) break;
                    if (c.state != State.AWAITING_OBSERVER) {
                        c.state = State.AWAITING_OBSERVER;
                        c.offers = Collections.emptyList();
                        changed();
                    }
                    break;
                case 6:
                    c.catalogue = parseCatalogue(nativeCatalogueRows(owner));
                    String projects = nativeProjectRows(owner);
                    c.workbench = projects != null;
                    if (projectForeground) {
                        if (projects != null) {
                            c.projects = parseProjectRows(projects);
                            c.projectReadState = ProjectReadState.READY;
                        }
                    }
                    c.share = 0;
                    nativeCancelShares(owner);
                    if (c.shareFacade != null) c.shareFacade.close();
                    c.shareFacade = null;
                    c.state = State.CATALOGUE_READY;
                    changed();
                    return;
                case 10:
                    stopObserver(c, State.CATALOGUE_PREPARING);
                    return;
                case 5:
                    c.observer = nativeShareObserverHandle(owner);
                    if (c.observer == 0 || ((c.management || c.launching) && !c.requestedControl)) { stopObserver(c, State.UNAVAILABLE); return; }
                    if (c.requestedControl) {
                        c.management = false;
                        c.launching = false;
                        c.requestedControl = false;
                        c.autoOpenControl.set(c.observer);
                    }
                    c.offers = Collections.emptyList();
                    long observer = c.observer;
                    schedule(() -> pollObserver(c, observer));
                    return;
                default:
                    stopObserver(c, State.UNAVAILABLE);
                    return;
            }
            if (continuePolling) schedule(() -> pollShares(c, owner));
        } catch (Exception | LinkageError e) { stopObserver(c, State.UNAVAILABLE); }
    }

    static List<CatalogueRow> parseCatalogue(String input) throws org.json.JSONException {
        if (input == null || input.length() > 1048576)
            throw new org.json.JSONException("Invalid catalogue");
        org.json.JSONArray items = new org.json.JSONArray(input);
        if (items.length() > 8192) throw new org.json.JSONException("Too many catalogue rows");
        List<CatalogueRow> rows = new java.util.ArrayList<>();
        for (int i = 0; i < items.length(); i++) {
            org.json.JSONObject item = items.getJSONObject(i);
            Object title = item.get("title");
            Object state = item.get("lifecycle");
            boolean hasReference = item.has("reference");
            boolean hasHistory = item.has("history_reference");
            boolean hasProvider = item.has("provider");
            boolean hasProject = item.has("project_label");
            boolean hasActivity = item.has("activity_ms");
            Object activity = hasActivity ? item.get("activity_ms") : null;
            Object provider = hasProvider ? item.get("provider") : null;
            Object project = hasProject ? item.get("project_label") : null;
            if (item.length() != 2 + (hasReference ? 1 : 0) + (hasHistory ? 1 : 0)
                + (hasProvider ? 1 : 0) + (hasProject ? 1 : 0) + (hasActivity ? 1 : 0) ||
                (hasActivity && (!(activity instanceof Long) || (long)activity < 946684800000L || (long)activity > 253402300799999L)) ||
                (hasProvider && !("codex".equals(provider) || "claude".equals(provider) || "opencode".equals(provider))) ||
                (hasProject && (!hasProvider || !(project instanceof String) || !validCatalogueProject((String)project))) ||
                !(title instanceof String) ||
                !("open".equals(state) || "closed".equals(state) || "history".equals(state)) ||
                !SessionDisplayTitle.valid((String) title) || (hasReference && !("open".equals(state) || "closed".equals(state))))
                throw new org.json.JSONException("Invalid catalogue row");
            byte[] reference = hasReference ? parseCatalogueReference(item.getJSONArray("reference")) : null;
            byte[] history = hasHistory ? parseCatalogueReference(item.getJSONArray("history_reference")) : null;
            if (reference != null && history != null && java.security.MessageDigest.isEqual(reference, history))
                throw new org.json.JSONException("References must be purpose-specific");
            rows.add(new CatalogueRow((String)title, (String)state, reference, history, (String)provider, (String)project, hasActivity ? (long)activity : 0L));
        }
        return Collections.unmodifiableList(rows);
    }

    private static boolean validCatalogueProject(String label) {
        return !label.isEmpty() && label.equals(label.trim()) && !".".equals(label) && !"..".equals(label)
            && label.getBytes(java.nio.charset.StandardCharsets.UTF_8).length <= 96
            && label.codePoints().noneMatch(c -> c == '/' || c == 92 || c == ':' || Character.isISOControl(c)
                || c == 0x200e || c == 0x200f || (c >= 0x202a && c <= 0x202e) || (c >= 0x2066 && c <= 0x2069));
    }

    private static byte[] parseCatalogueReference(org.json.JSONArray array) throws org.json.JSONException {
        if (array.length() != 32) throw new org.json.JSONException("Invalid reference");
        byte[] id = new byte[32];
        int nonzero = 0;
        for (int j = 0; j < 32; j++) {
            Object raw = array.get(j);
            if (!(raw instanceof Integer) || (int)raw < 0 || (int)raw > 255)
                throw new org.json.JSONException("Invalid reference");
            nonzero |= (int)raw;
            id[j] = (byte)(int)raw;
        }
        if (nonzero == 0) throw new org.json.JSONException("Invalid reference");
        return id;
    }

    private static List<Offer> parseOffers(long owner, String input) throws org.json.JSONException {
        if (input == null || input.length() > 2048) throw new org.json.JSONException("Invalid share list");
        org.json.JSONArray items = new org.json.JSONArray(input);
        if (items.length() > 4) throw new org.json.JSONException("Too many shares");
        List<Offer> offers = new java.util.ArrayList<>();
        java.util.Set<String> ids = new java.util.HashSet<>();
        for (int i = 0; i < items.length(); i++) {
            org.json.JSONObject item = items.getJSONObject(i);
            String id = item.getString("id");
            String label = item.getString("label");
            String rawRole = item.getString("role");
            Role role = "observer".equals(rawRole) ? Role.OBSERVER :
                ("controller".equals(rawRole) ? Role.CONTROLLER : null);
            if (role == null || item.length() != 3 || !id.matches("[0-9a-f]{32}") || !ids.add(id) ||
                label.trim().isEmpty() || label.length() > 48 ||
                label.codePoints().anyMatch(ch -> Character.isISOControl(ch) ||
                    Character.getType(ch) == Character.FORMAT))
                throw new org.json.JSONException("Invalid share row");
            offers.add(new Offer(owner, id, label, role));
        }
        return Collections.unmodifiableList(offers);
    }

    private void pollObserver(Connection c, long observer) {
        if (closed.get() || observer == 0 || c.observer != observer) return;
        try {
            int state = nativeObserverState(observer);
            if (state == 1) { schedule(() -> pollObserver(c, observer)); return; }
            if (state != 2) { stopObserver(c); return; }
            Role expected = c.selectedOffer == null ? null : c.selectedOffer.role;
            int role = nativeViewerRole(observer);
            if (expected == null || (expected == Role.OBSERVER ? role != 1 : role != 2)) {
                stopObserver(c, State.UNAVAILABLE);
                return;
            }
            boolean controller = expected == Role.CONTROLLER;
            String text = controller ? nativeTakeControllerFrame(observer) : nativeTakeObserverText(observer);
            if (text != null) {
                if (controller) {
                    if (text.length() > 240000) throw new IllegalArgumentException("Projection too large");
                    org.json.JSONObject frame = new org.json.JSONObject(text);
                    long frameId = frame.getLong("id");
                    String literal = frame.getString("text");
                    if (frame.length() != 2 || frameId <= 0 || literal.length() > 100000)
                        throw new IllegalArgumentException("Invalid native frame");
                    if (frameId <= c.lastConfirmedFrame) throw new IllegalArgumentException("Stale native frame");
                    c.panelReady = false;
                    c.snapshot = new Session("current-session", c.selectedOffer.label, literal, frameId);
                } else c.snapshot = new Session("current-session", c.selectedOffer.label, text, 0);
            }
            boolean dialogueChanged = false;
            if (controller) {
                c.dialogueEligible = nativeDialogueEligible(observer);
                String dialogue = nativeTakeDialoguePage(observer);
                if (dialogue != null) {
                    DialogueSnapshot page = parseDialogue(dialogue);
                    synchronized (c) {
                        if (c.dialogueOffset == page.offset && c.observer == observer) {
                            c.dialogue = page;
                            dialogueChanged = true;
                        }
                    }
                }
            }
            State connected = controller ? State.CONTROLLING : State.OBSERVING;
            if (c.state != connected || text != null || dialogueChanged) {
                c.state = connected;
                changed();
            }
            schedule(() -> pollObserver(c, observer));
        } catch (Exception | LinkageError e) { stopObserver(c); }
    }

    private static String controlContext(String project, String provider) {
        String cli = RemoteHomeView.providerName(provider);
        return project == null ? cli : cli.isEmpty() ? project : project + " · " + cli;
    }

    String controlTitle(Desktop desktop) {
        Connection c = paired.get(desktop.localId);
        return c != null && controlHandle(desktop) != 0 && c.selectedOffer != null ? c.selectedOffer.label : "";
    }

    String controlContext(Desktop desktop) {
        Connection c = paired.get(desktop.localId);
        return c != null && controlHandle(desktop) != 0 ? c.controlContext : "";
    }

    long controlHandle(Desktop desktop) {
        Connection c = paired.get(desktop.localId);
        return verified(desktop) && c.state == State.CONTROLLING && c.observer != c.stopRequestedHandle
            ? c.observer : 0;
    }

    boolean dialogueEligible(Desktop desktop, long handle) {
        Connection c = paired.get(desktop.localId);
        return c != null && controlHandle(desktop) == handle && c.dialogueEligible;
    }

    DialogueSnapshot dialogue(Desktop desktop, long handle) {
        Connection c = paired.get(desktop.localId);
        if (c == null || controlHandle(desktop) != handle) return null;
        DialogueSnapshot result = c.dialogue;
        return result != null && result.offset == c.dialogueOffset ? result : null;
    }

    boolean changeDialogue(Desktop desktop, long handle, int offset) {
        Connection c = paired.get(desktop.localId);
        if (c == null || handle == 0 || controlHandle(desktop) != handle) return false;
        try {
            synchronized (c) {
                if (controlHandle(desktop) != handle
                    || !TerminalViewMode.canSwitch(c.dialogueOffset, offset, c.dialogueEligible)
                    || !nativeSetDialoguePage(handle, offset))
                    return false;
                c.dialogueOffset = offset;
                c.dialogue = null;
                c.panelReady = false;
                return true;
            }
        } catch (RuntimeException | LinkageError closed) {
            return false;
        }
    }

    boolean controllerReady(Desktop desktop, long handle) {
        Connection c = paired.get(desktop.localId);
        return c != null && c.observer == handle && c.panelReady && c.state == State.CONTROLLING;
    }

    void confirmDisplayedFrame(Desktop desktop, long handle, long frameId) {
        Connection c = paired.get(desktop.localId);
        if (c == null || closed.get() || !verified(desktop)) return;
        executor.execute(() -> {
            try {
                if (!validControl(c, handle) || frameId <= c.lastConfirmedFrame) return;
                if (c.snapshot == null || c.snapshot.frameId != frameId) return;
                if (!nativeConfirmControllerFrame(handle, frameId)) {
                    stopObserver(c, State.UNAVAILABLE);
                    return;
                }
                c.lastConfirmedFrame = frameId;
                if (!c.panelReady) { c.panelReady = true; changed(); }
            } catch (RuntimeException | LinkageError e) { stopObserver(c, State.UNAVAILABLE); }
        });
    }

    void sendControl(Desktop desktop, long handle, String text, TerminalControlPanel.Key key,
            TerminalControlPanel.Completion completion) {
        Connection c = paired.get(desktop.localId);
        if (closed.get() || c == null || handle == 0 || (text == null) == (key == null)) {
            finishControl(completion, TerminalControlPanel.Result.REJECTED);
            return;
        }
        executor.execute(() -> {
            try {
                if (!validControl(c, handle) || !c.panelReady || c.inputPending || c.inputUncertain) {
                    finishControl(completion, TerminalControlPanel.Result.REJECTED);
                    return;
                }
                c.inputPending = true;
                long id = text != null ? nativeQueueControllerText(handle, text) :
                    nativeQueueControllerKey(handle, keyCode(key));
                if (id == 0) {
                    c.inputPending = false;
                    finishControl(completion, TerminalControlPanel.Result.REJECTED);
                } else {
                    long deadline = android.os.SystemClock.elapsedRealtime() + 10000;
                    schedule(() -> pollControl(c, handle, id, deadline, completion));
                }
            } catch (RuntimeException | LinkageError e) {
                c.inputPending = false;
                c.inputUncertain = true;
                finishControl(completion, TerminalControlPanel.Result.UNKNOWN);
            }
        });
    }

    private void pollControl(Connection c, long handle, long input, long deadline,
            TerminalControlPanel.Completion completion) {
        if (closed.get() || c.observer != handle) {
            finishControl(completion, TerminalControlPanel.Result.UNKNOWN);
            return;
        }
        int outcome = 0;
        try { outcome = nativeControllerInputOutcome(handle, input); }
        catch (RuntimeException | LinkageError ignored) {}
        if (outcome == 1 && android.os.SystemClock.elapsedRealtime() < deadline) {
            schedule(() -> pollControl(c, handle, input, deadline, completion));
            return;
        }
        c.inputPending = false;
        TerminalControlPanel.Result result;
        if (outcome == 2) result = TerminalControlPanel.Result.COMMITTED;
        else if (outcome == 3) result = TerminalControlPanel.Result.REJECTED;
        else {
            c.inputUncertain = true;
            result = TerminalControlPanel.Result.UNKNOWN;
        }
        finishControl(completion, result);
    }

    private boolean validControl(Connection c, long handle) {
        return !closed.get() && handle != c.stopRequestedHandle && c.observer == handle && c.state == State.CONTROLLING &&
            nativeViewerRole(handle) == 2;
    }

    private void finishControl(TerminalControlPanel.Completion completion, TerminalControlPanel.Result result) {
        activity.runOnUiThread(() -> { if (!closed.get() && !activity.isDestroyed()) completion.finish(result); });
    }

    private static int keyCode(TerminalControlPanel.Key key) {
        switch (key) {
            case ENTER: return 1;
            case BACKSPACE: return 2;
            case TAB: return 3;
            case ESCAPE: return 4;
            case UP: return 5;
            case DOWN: return 6;
            case LEFT: return 7;
            case RIGHT: return 8;
            case CTRL_C: return 9;
            default: throw new IllegalArgumentException("Unsupported key");
        }
    }

    void disconnectObserver(Desktop desktop) {
        Connection c = paired.get(desktop.localId);
        if (!closed.get() && verified(desktop)) executor.execute(() -> stopObserver(c));
    }

    void disconnectController(Desktop desktop, long exact) {
        Connection c = paired.get(desktop.localId);
        if (closed.get() || c == null || exact == 0 || !verified(desktop) || c.observer != exact) return;
        c.stopRequestedHandle = exact;
        executor.execute(() -> { if (c.observer == exact) stopObserver(c); });
    }

    private void stopObserver(Connection c) { stopObserver(c, State.DISCONNECTED); }

    private void stopObserver(Connection c, State terminal) {
        c.ordinaryCatalogueReadFailed = terminal == State.UNAVAILABLE && c.state == State.LOADING_SHARES
            && !c.archiveCatalogue && !c.management && !c.launching;
        long observer = c.observer;
        long share = c.share;
        NativeKeystoreBridge facade = c.shareFacade;
        c.observer = 0;
        c.share = 0;
        c.shareFacade = null;
        c.snapshot = null;
        c.selectedOffer = null;
        c.controlContext = "";
        c.inputPending = false;
        c.inputUncertain = false;
        c.panelReady = false;
        c.lastConfirmedFrame = 0;
        c.dialogue = null;
        c.dialogueEligible = false;
        c.dialogueOffset = -1;
        c.offers = Collections.emptyList();
        c.catalogue = Collections.emptyList();
        c.projects = Collections.emptyList();
        c.projectReadState = ProjectReadState.IDLE;
        c.readingProjects = false;
        c.projectKeys = null;
        c.readingHistory = false;
        c.managementRows = Collections.emptyList();
        c.requestedManagementReference = null;
        c.catalogueActionNotDispatched = null;
        c.requestedCatalogueAction = null;
        c.requestedCatalogueTitle = null;
        c.requestedCatalogueLifecycle = null;
        c.targetSheetPending.set(false);
        c.managementProjection = null;
        c.requestedProjection = false;
        c.requestedControl = false;
        c.autoOpenControl.set(0);
        c.management = false;
        c.launching = false;
        c.workbench = false;
        c.launchChoices = Collections.emptyList();
        c.refreshAfterManagement = null;
        c.state = terminal;
        try {
            if (observer != 0) nativeCancelObserver(observer);
        } finally {
            try { if (share != 0) nativeCancelShares(share); }
            finally {
                if (facade != null) facade.close();
                changed();
            }
        }
    }

    private void changed() {
        activity.runOnUiThread(() -> { if (!closed.get() && !activity.isDestroyed()) onChanged.run(); });
    }

    private void schedule(Runnable action) {
        if (!closed.get()) executor.schedule(action, 400, TimeUnit.MILLISECONDS);
    }

    private void cancelPending() {
        Attempt attempt = pending;
        pending = null;
        if (attempt == null) return;
        if (attempt.handle != 0) nativeCancelPairing(attempt.handle);
        if (attempt.facade != null) attempt.facade.close();
    }

    void cancelEnrollment(java.util.function.Consumer<Boolean> completion) {
        PairingDispatch dispatch = pairingDispatch;
        if (dispatch == null || closed.get()) return;
        dispatch.cancelBeforeSend();
        executor.execute(() -> {
            Attempt attempt = pending;
            if (attempt == null || attempt.dispatch != dispatch) return;
            boolean removed = false;
            try { removed = recovery.remove(attempt.id); }
            catch (RuntimeException ignored) { /* 无法确认记录已移除时，不报告取消成功。 */ }
            try { cancelPending(); }
            finally { completion.accept(removed); }
        });
    }


    @Override public void close() {
        if (!closed.compareAndSet(false, true)) return;
        executor.execute(() -> {
            try {
                cancelPending();
                for (Connection c : paired.values()) {
                    stopObserver(c);
                    if (c.pairing != 0) nativeCancelPairing(c.pairing);
                    if (c.facade != null) c.facade.close();
                }
            } finally { executor.shutdown(); }
        });
    }

    private static HardwareIdentity provision(IdentityProvider keys, UUID id, HardwareIdentity.Usage usage)
            throws Exception {
        byte[] challenge = new byte[32];
        new SecureRandom().nextBytes(challenge);
        return keys.provision(id, usage, challenge);
    }

    private static byte[] localId(UUID id) {
        return ByteBuffer.allocate(16).putLong(id.getMostSignificantBits())
            .putLong(id.getLeastSignificantBits()).array();
    }

    private static final class Attempt {
        final PairingRecoveryLink link;
        final UUID id;
        final EnrollmentCallback callback;
        final PairingDispatch dispatch;
        long handle;
        NativeKeystoreBridge facade;
        Attempt(PairingInvite invite, UUID id, EnrollmentCallback callback, PairingDispatch dispatch) {
            this.id = id;
            this.dispatch = dispatch;
            this.link = new PairingRecoveryLink(id, invite.relay,
                invite.hostEndpointId != null ? invite.hostEndpointId : invite.hostFingerprintPrefix);
            this.callback = callback;
        }
    }

    private static final class Connection {
        final Desktop desktop;
        final long pairing;
        final NativeKeystoreBridge facade;
        long share;
        NativeKeystoreBridge shareFacade;
        volatile List<Offer> offers = Collections.emptyList();
        volatile List<CatalogueRow> catalogue = Collections.emptyList();
        volatile List<ProjectRow> projects = Collections.emptyList();
        volatile ProjectReadState projectReadState = ProjectReadState.IDLE;
        volatile boolean readingProjects;
        IdentityProvider projectKeys;
        int projectPrepareRetries;
        boolean readingHistory;
        volatile List<ManagementItem> managementRows = Collections.emptyList();
        byte[] requestedManagementReference;
        Runnable catalogueActionNotDispatched;
        MobileSessionActions requestedCatalogueAction;
        String requestedCatalogueTitle;
        String requestedCatalogueLifecycle;
        final java.util.concurrent.atomic.AtomicBoolean targetSheetPending = new java.util.concurrent.atomic.AtomicBoolean();
        volatile boolean management;
        volatile boolean launching;
        volatile boolean workbench;
        volatile boolean ordinaryCatalogueReadFailed;
        volatile List<LaunchChoice> launchChoices = Collections.emptyList();
        volatile int managementOutcome;
        IdentityProvider refreshAfterManagement;
        volatile boolean requestedProjection;
        volatile boolean requestedControl;
        final java.util.concurrent.atomic.AtomicLong autoOpenControl = new java.util.concurrent.atomic.AtomicLong();
        volatile String managementProjection;
        volatile boolean archiveCatalogue;
        volatile long observer;
        volatile long stopRequestedHandle;
        Offer selectedOffer;
        String controlContext = "";
        volatile boolean panelReady;
        long lastConfirmedFrame;
        volatile boolean dialogueEligible;
        volatile int dialogueOffset = -1;
        volatile DialogueSnapshot dialogue;
        boolean inputPending;
        boolean inputUncertain;
        volatile State state = State.DISCONNECTED;
        volatile Session snapshot;
        Connection(Desktop desktop, long pairing, NativeKeystoreBridge facade) {
            this.desktop = desktop; this.pairing = pairing; this.facade = facade;
        }
    }

    static native int nativeAndroidAbiVersion();
    static native long nativeBeginPairing(NativeKeystoreBridge facade, byte[] localId, String canonicalWss,
        byte[] code, byte[] hostCommitment, byte[] endpointSpki, byte[] relaySpki, byte[] approvalSpki);
    static native int nativePairingState(long handle);
    static native String nativePairingHostId(long handle);
    static native void nativeCancelPairing(long handle);
    static native String nativeReadPairedHostId(NativeKeystoreBridge facade, byte[] localId,
        String canonicalWss, byte[] endpointSpki, byte[] relaySpki, byte[] approvalSpki);
    static native long nativeLoadShares(NativeKeystoreBridge facade, byte[] localId,
        String canonicalWss, byte[] endpointSpki, byte[] relaySpki, byte[] approvalSpki);
    static native long nativeLoadArchivedShares(NativeKeystoreBridge facade, byte[] localId,
        String canonicalWss, byte[] endpointSpki, byte[] relaySpki, byte[] approvalSpki);
    static native long nativeLoadManagementList(NativeKeystoreBridge facade, byte[] localId,
        String canonicalWss, byte[] endpointSpki, byte[] relaySpki, byte[] approvalSpki, boolean archived);
    static native String nativeManagementRows(long handle);
    static native boolean nativeSubmitManagement(long handle, byte[] opaqueReference, byte[] typedAction);
    static native int nativeManagementOutcome(long handle);
    static native String nativeManagementProjection(long handle);
    static native int nativeShareState(long handle);
    static native String nativeShareOffers(long handle);
    static native String nativeCatalogueRows(long handle);
    static native long nativeLoadLaunchChoices(NativeKeystoreBridge facade, byte[] localId,
        String origin, byte[] endpoint, byte[] relay, byte[] approval);
    static native String nativeLaunchChoices(long handle);
    static native long nativeLoadHistory(NativeKeystoreBridge facade, byte[] localId, String origin,
        byte[] endpoint, byte[] relay, byte[] approval, byte[] reference, int offset);
    static native String nativeHistoryPage(long handle);
    static native long nativeLoadProjects(NativeKeystoreBridge facade, byte[] localId,
        String canonicalWss, byte[] endpointSpki, byte[] relaySpki, byte[] approvalSpki);
    static native String nativeProjectRows(long handle);
    static native boolean nativeChooseShare(long handle, String offer);
    static native long nativeShareObserverHandle(long handle);
    static native void nativeCancelShares(long handle);
    static native int nativeViewerRole(long handle);
    static native String nativeTakeControllerFrame(long handle);
    static native boolean nativeDialogueEligible(long handle);
    static native boolean nativeSetDialoguePage(long handle, int offset);
    static native String nativeTakeDialoguePage(long handle);
    static native boolean nativeConfirmControllerFrame(long handle, long frameId);
    static native long nativeQueueControllerText(long handle, String text);
    static native long nativeQueueControllerKey(long handle, int key);
    static native int nativeControllerInputOutcome(long handle, long input);
    static native int nativeObserverState(long handle);
    static native String nativeTakeObserverText(long handle);
    static native void nativeCancelObserver(long handle);
}
