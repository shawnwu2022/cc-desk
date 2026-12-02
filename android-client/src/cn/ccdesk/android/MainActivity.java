package cn.ccdesk.android;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.text.InputType;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.EditText;
import android.widget.PopupMenu;
import android.widget.ScrollView;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.io.IOException;
import java.net.URI;
import java.util.List;
import java.util.UUID;

public final class MainActivity extends Activity {
    private static final String HOME_SESSIONS = "home.sessions";
    private static final String HOME_SESSION_FILTER = "home.sessionFilter";
    private static final String HOME_SETTINGS = "home.settings";
    private static final String HOME_SETTINGS_RETURN = "home.settingsReturn";
    private static final String HOME_PROJECTS = "home.projects";
    private static final String APPEARANCE = "appearance";
    private static final long ORDINARY_RETRY_MS = 5 * 60_000L;
    private static final long PREPARING_RETRY_MS = 3_000L;
    private static final long NETWORK_SETTLE_MS = 500L;
    private static final int MAX_PREPARING_RETRIES = SharedCatalogueProgress.FAST_RETRY_LIMIT;
    private LinearLayout content;
    private RemoteHomeView home;
    private WholeDesktopLauncher wholeDesktop;
    private SessionBrowser sessionBrowser;
    private boolean showingSessions;
    private boolean showingSettings;
    private enum SettingsReturn { DEVICES, SESSIONS, PROJECTS }
    private SettingsReturn settingsReturn = SettingsReturn.SESSIONS;
    private boolean showingProjects;
    private DesktopBackend.Desktop projectDesktop;
    private MobileAppearance appearance;
    private boolean projectionForeground;
    private boolean returnedFromStop;
    private volatile long catalogueForegroundEpoch;
    private boolean projectForegroundReady;
    private boolean initialProjectRead;
    private long projectForegroundEpoch;
    private AlertDialog transcriptDialog;
    private DesktopBackend.Desktop transcriptDesktop;
    private Runnable suspendTranscript;
    private final java.util.Set<UUID> initialSessionLoads = new java.util.HashSet<>();
    private final Handler sessionRetryHandler = new Handler(Looper.getMainLooper());
    private final Runnable retryOrdinarySessions = this::retryOrdinarySessionsWhileForeground;
    private final Runnable retryAfterNetworkChange = this::retryOrdinaryAfterNetworkChange;
    private android.net.ConnectivityManager connectivityManager;
    private android.net.ConnectivityManager.NetworkCallback networkCallback;
    private android.net.Network validatedNetwork;
    private final Runnable retryPreparingCatalogues = this::retryPreparingCataloguesWhileForeground;
    private final java.util.Map<UUID, Integer> preparingRetries = new java.util.HashMap<>();
    private final java.util.Map<UUID, TextView> managementViewports = new java.util.HashMap<>();
    private boolean lastHomeSessions;
    private UUID lastHomeSelection;
    private DesktopStore store;
    private NativeDesktopBackend backend;
    private boolean initialRestorePending = true;
    private boolean restoringDevices;
    private WorkbenchFilter restoredSessionFilter = WorkbenchFilter.ALL;
    private UUID recheckingSavedDesktop;
    private boolean pairingPending;
    private boolean enrollmentStarted;
    private boolean cancellingEnrollment;
    private enum PairingNotice { NONE, FAILED, HARDWARE_UNAVAILABLE, BIOMETRICS_NOT_ENROLLED, SAVED, CANCELLED, CANCEL_UNCONFIRMED }
    private PairingNotice pairingNotice = PairingNotice.NONE;
    private TerminalControlPanel controlPanel;
    private DesktopBackend.Desktop controlDesktop;
    private long controlHandle;
    private UUID selected;
    private UUID scanOwner;
    private PairingInvite pendingConfirmation;
    private long enrollmentEpoch;
    private boolean active;

    private final DesktopBackend.IdentityProvider identities = new DesktopBackend.IdentityProvider() {
        @Override public HardwareIdentity open(UUID localId, HardwareIdentity.Usage usage) throws Exception {
            return HardwareIdentity.open(localId, usage);
        }
        @Override public HardwareIdentity provision(UUID localId, HardwareIdentity.Usage usage,
                byte[] approvedChallenge) throws Exception {
            return HardwareIdentity.provision(localId, usage, approvedChallenge, true);
        }
    };

    @Override public void onCreate(Bundle state) {
        appearance = MobileAppearance.fromPreference(getPreferences(MODE_PRIVATE).getString(APPEARANCE, null));
        setTheme(useDarkPalette() ? android.R.style.Theme_Material_NoActionBar
            : android.R.style.Theme_Material_Light_NoActionBar);
        super.onCreate(state);
        showingSettings = state != null && state.getBoolean(HOME_SETTINGS, false);
        if (showingSettings) {
            String saved = state.getString(HOME_SETTINGS_RETURN, SettingsReturn.SESSIONS.name());
            if (SettingsReturn.DEVICES.name().equals(saved)) settingsReturn = SettingsReturn.DEVICES;
            else if (SettingsReturn.PROJECTS.name().equals(saved)) settingsReturn = SettingsReturn.PROJECTS;
        }
        showingProjects = !showingSettings && state != null && state.getBoolean(HOME_PROJECTS, false);
        showingSessions = !showingSettings && !showingProjects && (state == null || state.getBoolean(HOME_SESSIONS, true));
        if (showingSessions && state != null)
            restoredSessionFilter = WorkbenchFilter.fromSavedName(state.getString(HOME_SESSION_FILTER));
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        getWindow().setDecorFitsSystemWindows(false);
        getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
        store = new DesktopStore(this);
        wholeDesktop = new WholeDesktopLauncher(this);
        backend = NativeDesktopBackend.load(this, store, this::updateConnectionViews,
            this::updateManagementProjection);
        String last = getPreferences(MODE_PRIVATE).getString("selected", null);
        if (last != null) {
            try { selected = UUID.fromString(last); }
            catch (IllegalArgumentException ignored) {}
        }
        active = true;
        restoreInitialDevices();
        render();
    }

    private void restoreInitialDevices() {
        if (!initialRestorePending || backend == null) return;
        List<DesktopBackend.Desktop> rows;
        try {
            rows = ordinaryReadOrder();
        } catch (IOException ignored) {
            return;
        }
        initialRestorePending = false;
        restoringDevices = true;
        backend.restore(rows, identities, () -> {
            restoringDevices = false;
            if (active) render();
        });
    }

    @Override public void onConfigurationChanged(android.content.res.Configuration configuration) {
        super.onConfigurationChanged(configuration);
        if (appearance != MobileAppearance.SYSTEM) return;
        boolean dark = useDarkPalette();
        setTheme(dark ? android.R.style.Theme_Material_NoActionBar
            : android.R.style.Theme_Material_Light_NoActionBar);
        if (controlPanel != null) {
            // 只切换颜色，保留控制句柄、未发送输入及原回执状态。
            controlPanel.applyAppearance(dark);
            return;
        }
        SessionBrowser previous = active && projectionForeground && showingSessions && lastHomeSessions
            && home.root.isAttachedToWindow() && java.util.Objects.equals(lastHomeSelection, selected)
            ? sessionBrowser : null;
        lastHomeSessions = false;
        renderWithPaletteSource(previous);
    }

    @Override protected void onSaveInstanceState(Bundle state) {
        super.onSaveInstanceState(state);
        state.putBoolean(HOME_SESSIONS, showingSessions);
        if (showingSessions && sessionBrowser != null)
            state.putString(HOME_SESSION_FILTER, sessionBrowser.filter.name());
        state.putBoolean(HOME_SETTINGS, showingSettings);
        if (showingSettings) state.putString(HOME_SETTINGS_RETURN, settingsReturn.name());
        state.putBoolean(HOME_PROJECTS, showingProjects);
    }

    @Override public void onDestroy() {
        active = false;
        closeTranscript();
        if (controlPanel != null) controlPanel.closeLocally();
        ScanMailbox.clear(scanOwner);
        if (pendingConfirmation != null) pendingConfirmation.close();
        enrollmentEpoch++;
        if (backend != null) backend.close();
        super.onDestroy();
    }

    private void render() { renderWithPaletteSource(null); }

    private void renderWithPaletteSource(SessionBrowser paletteSource) {
        if (transcriptDesktop != null) {
            if (!showingSessions || !projectionForeground || !canUseDesktop(transcriptDesktop)) {
                closeTranscript();
            } else {
                DesktopBackend.State state = backend.state(transcriptDesktop);
                if (state == DesktopBackend.State.DISCONNECTED || state == DesktopBackend.State.UNAVAILABLE) {
                    if (suspendTranscript != null) suspendTranscript.run();
                } else if (state != DesktopBackend.State.CATALOGUE_READY) closeTranscript();
            }
        }
        if (showingSessions && lastHomeSessions && sessionBrowser != null && home.root.isAttachedToWindow()
            && java.util.Objects.equals(lastHomeSelection, selected)) {
            sessionBrowser.refresh();
            return;
        }
        sessionBrowser = null;
        managementViewports.clear();
        RemoteHomeView previous = home;
        int scrollY = previous != null && (paletteSource != null || lastHomeSessions == showingSessions
            && java.util.Objects.equals(lastHomeSelection, selected)) ? previous.scroll.getScrollY() : 0;
        WorkbenchScope scrollScope = null;
        home = new RemoteHomeView(this, useDarkPalette());
        content = home.body;
        home.build(showingSessions, showingSettings, showingProjects, () -> navigateHome(false),
            () -> navigateHome(true), this::navigateSettings, this::navigateProjects);
        setContentView(home.root);
        home.root.requestApplyInsets();
        lastHomeSessions = showingSessions;
        lastHomeSelection = selected;
        if (showingSettings) {
            renderAppearance();
            return;
        }
        try {
            List<DesktopBackend.Desktop> rows = store.read();
            if (selected != null && rows.stream().noneMatch(row -> row.localId.equals(selected))) selected = null;
            if (showingProjects) renderProjects(rows);
            else if (showingSessions) {
                WorkbenchScope scope = workbenchScope(rows);
                SessionBrowser restore = paletteSource != null && java.util.Objects.equals(lastHomeSelection, selected)
                    && scope != null && scope.matches(paletteSource.renderedScope) ? paletteSource : null;
                renderSessions(rows, scope, restore);
                if (restore != null) scrollScope = scope;
            } else renderDevices(rows);
        } catch (IOException e) {
            LinearLayout card = home.card(content);
            home.title(card, "无法读取设备", 19, true);
            home.body(card, "本机保存的设备暂不可用，没有发起连接。", 15);
            home.action(card, "重试", true, () -> {
                restoreInitialDevices();
                render();
            });
        }
        if (scrollY > 0 && (paletteSource == null || scrollScope != null)) {
            RemoteHomeView shown = home;
            SessionBrowser browser = sessionBrowser;
            long generation = browser == null ? 0 : browser.scrollResultGeneration;
            WorkbenchScope expectedScope = scrollScope;
            shown.scroll.post(() -> {
                if (home == shown && (browser == null || browser.canRestoreScroll(shown, generation))
                    && (expectedScope == null || expectedScope.matches(workbenchScope(browser.rows))))
                    shown.scroll.scrollTo(0, scrollY);
            });
        }
    }

    private void navigateHome(boolean sessions) {
        if (!showingSettings && !showingProjects && showingSessions == sessions) return;
        showingSettings = false;
        showingProjects = false;
        clearProjectPage();
        showingSessions = sessions;
        if (!sessions) stopManagementViews();
        loadInitialOrdinarySessions();
        schedulePreparingCatalogueRetry();
        render();
    }

    private void navigateSettings() {
        if (showingSettings) return;
        settingsReturn = showingProjects ? SettingsReturn.PROJECTS
            : showingSessions ? SettingsReturn.SESSIONS : SettingsReturn.DEVICES;
        showingSettings = true;
        showingSessions = false;
        showingProjects = false;
        clearProjectPage();
        stopManagementViews();
        loadInitialOrdinarySessions();
        schedulePreparingCatalogueRetry();
        render();
    }

    private void navigateProjects() {
        if (showingProjects) return;
        showingProjects = true;
        showingSessions = false;
        showingSettings = false;
        initialProjectRead = true;
        stopManagementViews();
        render();
    }

    private void clearProjectPage() {
        initialProjectRead = false;
        DesktopBackend.Desktop previous = projectDesktop;
        projectDesktop = null;
        if (previous != null && backend != null) backend.clearProjects(previous);
    }

    private void renderProjects(List<DesktopBackend.Desktop> rows) {
        home.title(content, "项目", 24, true);
        if (restoringDevices) {
            home.body(content, "正在验证已配对设备…", 15);
            return;
        }
        if (backend != null && !projectForegroundReady) {
            if (projectionForeground) home.status(content, "正在准备项目列表…", true);
            return;
        }
        List<DesktopBackend.Desktop> eligible = new java.util.ArrayList<>();
        for (DesktopBackend.Desktop row : rows) {
            if (canUseDesktop(row) && backend.state(row) != DesktopBackend.State.REVOKED)
                eligible.add(row);
        }
        if (projectDesktop != null && eligible.stream().noneMatch(row -> sameProjectDesktop(projectDesktop, row)))
            clearProjectPage();
        if (eligible.isEmpty()) {
            home.body(content, "先配对一台电脑，再读取它授权共享的项目。", 15);
            home.action(content, "前往设备", false, () -> navigateHome(false));
            return;
        }
        if (projectDesktop == null && eligible.size() == 1) projectDesktop = eligible.get(0);
        else if (projectDesktop == null) initialProjectRead = false;
        LinearLayout toolbar = home.compactToolbar(content);
        DesktopBackend.Desktop target = projectDesktop;
        String device = target == null ? "选择电脑" : displayName(rows, target);
        home.workbenchScope(home.compactAction(toolbar, device + " ▾", true,
            () -> chooseProjectDesktop(rows, eligible)));
        if (target == null) {
            home.body(content, "请选择项目来源。手机只显示已授权项目的别名，不显示电脑上的路径。", 15);
            return;
        }
        NativeDesktopBackend.ProjectReadState state = backend.projectReadState(target);
        if (initialProjectRead && state != NativeDesktopBackend.ProjectReadState.LOADING) {
            initialProjectRead = false;
            if (state == NativeDesktopBackend.ProjectReadState.IDLE) {
                home.status(content, "正在读取项目…", true);
                backend.loadProjects(target, identities);
                return;
            }
        }
        if (state != NativeDesktopBackend.ProjectReadState.LOADING)
            home.compactAction(toolbar, state == NativeDesktopBackend.ProjectReadState.READY ? "刷新" : "读取",
                false, () -> refreshVisibleProjects(target));
        home.rule(content);
        switch (state) {
            case IDLE:
                home.body(content, "如果这台电脑还没有授权，请在电脑上允许此手机完整访问 CC Desk。", 15);
                break;
            case LOADING:
                home.status(content, "正在读取项目…", true);
                break;
            case BUSY:
                home.body(content, "正在读取会话或使用终端，未中断该连接。请稍后重试。", 15);
                break;
            case PREPARING:
                home.body(content, "电脑还在准备项目列表，请稍后点读取重试。", 15);
                break;
            case UNAVAILABLE:
                home.body(content, "未收到项目列表。请确认电脑在线，且已允许此手机完整访问 CC Desk。", 15);
                break;
            case READY:
                List<NativeDesktopBackend.ProjectRow> projects = backend.projectRows(target);
                if (projects.isEmpty()) {
                    home.body(content, "这台电脑没有返回可显示的项目。", 15);
                    home.body(content, "未设置别名的项目不会显示。", 13);
                }
                else for (NativeDesktopBackend.ProjectRow project : projects)
                    home.projectRow(content, project.alias, project.providers);
                break;
        }
    }

    private void refreshVisibleProjects(DesktopBackend.Desktop target) {
        if (!active || !showingProjects || !projectionForeground || !projectForegroundReady
                || projectDesktop != target || !canUseDesktop(target)) return;
        long epoch = projectForegroundEpoch;
        backend.loadProjects(target, identities, () -> {
            if (active && showingProjects && projectionForeground && projectForegroundReady
                    && epoch == projectForegroundEpoch && projectDesktop == target && canUseDesktop(target)) {
                android.widget.Toast.makeText(this, "这台电脑正在处理其他请求，项目未刷新。请稍后重试。",
                    android.widget.Toast.LENGTH_SHORT).show();
            }
        });
    }

    private static boolean sameProjectDesktop(DesktopBackend.Desktop current, DesktopBackend.Desktop candidate) {
        return current != null && current.localId.equals(candidate.localId) && current.hostId.equals(candidate.hostId)
            && current.relay.equals(candidate.relay);
    }

    private void chooseProjectDesktop(List<DesktopBackend.Desktop> rows,
            List<DesktopBackend.Desktop> eligible) {
        String[] names = new String[eligible.size()];
        for (int i = 0; i < eligible.size(); i++) names[i] = displayName(rows, eligible.get(i));
        new AlertDialog.Builder(this).setTitle("项目来源")
            .setItems(names, (dialog, index) -> {
                DesktopBackend.Desktop target = eligible.get(index);
                if (!showingProjects || !projectForegroundReady || !canUseDesktop(target)
                    || backend.state(target) == DesktopBackend.State.REVOKED) return;
                if (sameProjectDesktop(projectDesktop, target)) return;
                clearProjectPage();
                projectDesktop = target;
                render();
                if (backend.projectReadState(target) == NativeDesktopBackend.ProjectReadState.IDLE)
                    backend.loadProjects(target, identities);
            }).setNegativeButton("取消", null).show();
    }

    private boolean useDarkPalette() {
        boolean systemDark = (getResources().getConfiguration().uiMode
            & android.content.res.Configuration.UI_MODE_NIGHT_MASK)
            == android.content.res.Configuration.UI_MODE_NIGHT_YES;
        return appearance.isDark(systemDark);
    }

    private void renderAppearance() {
        home.title(content, "设置", 24, true);
        home.title(content, "外观", 16, true);
        android.widget.RadioGroup group = new android.widget.RadioGroup(this);
        content.addView(group);
        for (MobileAppearance mode : MobileAppearance.values()) {
            android.widget.RadioButton option = new android.widget.RadioButton(this);
            option.setId(android.view.View.generateViewId());
            option.setText(mode == MobileAppearance.LIGHT ? "浅色"
                : mode == MobileAppearance.DARK ? "深色" : "跟随系统");
            option.setTag(mode);
            option.setMinHeight(Math.round(48 * getResources().getDisplayMetrics().density));
            group.addView(option);
            if (mode == appearance) group.check(option.getId());
        }
        group.setOnCheckedChangeListener((view, checkedId) -> {
            android.view.View selection = view.findViewById(checkedId);
            if (selection == null || !(selection.getTag() instanceof MobileAppearance)) return;
            MobileAppearance next = (MobileAppearance) selection.getTag();
            if (next == appearance) return;
            boolean wasDark = useDarkPalette();
            appearance = next;
            getPreferences(MODE_PRIVATE).edit().putString(APPEARANCE, next.preferenceKey()).apply();
            if (wasDark != useDarkPalette()) recreate();
        });
    }

    private void renderDevices(List<DesktopBackend.Desktop> rows) {
        home.title(content, "设备", 28, true);
        home.body(content, "管理已配对的电脑。断开连接不会移除设备。", 15);
        if (backend == null) home.body(content, "本版本没有可用的连接组件，仍可查看本机记录。", 15);
        for (DesktopBackend.Desktop row : rows) {
            LinearLayout card = home.card(content);
            String name = displayName(rows, row);
            home.title(card, name, 20, true);
            if (canUseDesktop(row)) {
                DesktopBackend.State state = backend.state(row);
                home.status(card, deviceStatus(state, row.localId), isEngaged(state));
            } else {
                boolean checking = restoringDevices || row.localId.equals(recheckingSavedDesktop);
                home.status(card, checking ? "正在验证本机配对凭据…" : "已保存 · 配对凭据尚未验证", checking);
                home.body(card, "凭据验证前无法查看远程会话。", 15);
                if (backend != null && !checking) {
                    home.action(card, "重新验证配对凭据", false, () -> retrySavedDesktop(row))
                        .setEnabled(recheckingSavedDesktop == null);
                }
            }
            if (canUseDesktop(row) && backend.state(row) != DesktopBackend.State.REVOKED) {
                home.action(card, "查看会话", true, () -> {
                    select(row.localId);
                    refreshDesktop(row);
                }).setContentDescription("查看 " + name + " 的会话");
            }
            if (canUseDesktop(row) && backend.state(row) != DesktopBackend.State.REVOKED) {
                if (wholeDesktop.configured(row.localId)) {
                    home.action(card, "控制电脑（RustDesk）", false, () -> wholeDesktop.connect(row.localId))
                        .setContentDescription("通过 RustDesk 控制 " + name);
                }
            }
            home.action(card, "设备设置", false, anchor -> showDeviceSettings(row, name, anchor))
                .setContentDescription("打开 " + name + " 的设备设置");
        }
        if (pairingPending) {
            LinearLayout card = home.card(content);
            if (enrollmentStarted) {
                home.title(card, "等待电脑确认", 20, true);
                home.body(card, "等电脑端出现配对请求后点同意。", 15);
            } else {
                home.title(card, "正在准备配对", 20, true);
                home.body(card, "正在创建这台手机的安全密钥。", 15);
            }
            home.action(card, cancellingEnrollment ? "正在取消…" : "取消配对", false,
                this::cancelEnrollment).setEnabled(!cancellingEnrollment);
        } else {
            LinearLayout card = home.card(content);
            if (pairingNotice == PairingNotice.FAILED) {
                home.title(card, "配对未完成", 20, true);
                home.body(card, "请检查电脑和中转是否可用。若邀请已过期或被拒绝，请在电脑上创建新的邀请后重试。", 15);
            } else if (pairingNotice == PairingNotice.HARDWARE_UNAVAILABLE) {
                home.title(card, "本机无法创建安全密钥", 20, true);
                home.body(card, "配对请求尚未发送。请确认手机支持硬件安全密钥，或改用另一台安卓手机。", 15);
            } else if (pairingNotice == PairingNotice.BIOMETRICS_NOT_ENROLLED) {
                home.title(card, "本机未录入强生物识别", 20, true);
                home.body(card, "配对请求尚未发送。如需配对，请先在安卓系统设置中录入设备支持的指纹或面容，再重试。", 15);
            } else if (pairingNotice == PairingNotice.SAVED) {
                home.title(card, "已配对并保存", 20, true);
                home.body(card, "可以在设备卡片中查看会话。是否有内容取决于电脑的共享授权。", 15);
            } else if (pairingNotice == PairingNotice.CANCELLED) {
                home.title(card, "已取消配对", 20, true);
            } else if (pairingNotice == PairingNotice.CANCEL_UNCONFIRMED) {
                home.title(card, "无法确认配对已取消", 20, true);
                home.body(card, "请检查设备列表。如果该电脑已配对，可在电脑端撤销手机授权。", 15);
            } else if (restoringDevices && rows.isEmpty()) {
                home.title(card, "正在恢复设备", 20, true);
                home.body(card, "正在检查本机保存的配对记录。", 15);
            } else if (rows.isEmpty()) {
                home.title(card, "配对第一台电脑", 20, true);
                home.body(card, "在电脑的远程连接页创建邀请，用手机扫描二维码或输入配对码。", 15);
            }
            home.action(card, "添加电脑", true, this::showPairingOptions).setEnabled(backend != null);
        }
    }

    private void retrySavedDesktop(DesktopBackend.Desktop desktop) {
        if (!active || !projectionForeground || backend == null || restoringDevices
                || recheckingSavedDesktop != null || canUseDesktop(desktop)) return;
        recheckingSavedDesktop = desktop.localId;
        render();
        backend.recheckSavedDesktop(desktop, identities, () -> {
            recheckingSavedDesktop = null;
            if (active && !showingSessions && !showingProjects && !showingSettings) {
                render();
                if (projectionForeground && !canUseDesktop(desktop))
                    android.widget.Toast.makeText(this, "本次未能验证原配对。原配对记录未更改。",
                        android.widget.Toast.LENGTH_LONG).show();
            }
        });
    }

    private void showDeviceSettings(DesktopBackend.Desktop desktop, String name, android.view.View anchor) {
        PopupMenu menu = new PopupMenu(this, anchor);
        menu.getMenu().add("改别名").setOnMenuItemClickListener(item -> {
            editDesktopAlias(desktop, name);
            return true;
        });
        if (canUseDesktop(desktop) && backend.state(desktop) != DesktopBackend.State.REVOKED) {
            boolean configured = wholeDesktop.configured(desktop.localId);
            menu.getMenu().add(configured ? "整机桌面设置" : "配置整机桌面").setOnMenuItemClickListener(item -> {
                if (canUseDesktop(desktop) && backend.state(desktop) != DesktopBackend.State.REVOKED) {
                    wholeDesktop.configure(desktop.localId, name, this::render);
                }
                return true;
            });
        }
        menu.show();
    }

    private void showPairingOptions() {
        if (backend == null || pairingPending || scanOwner != null) return;
        new AlertDialog.Builder(this)
            .setTitle("添加电脑")
            .setMessage("在电脑的远程连接页创建邀请。扫描二维码会自动填写连接信息；也可以手动输入配对码。")
            .setPositiveButton("扫描二维码", (dialog, which) -> scanPairing())
            .setNeutralButton("输入配对码", (dialog, which) -> manualPairing())
            .setNegativeButton("取消", null).show();
    }

    private static final class WorkbenchScope {
        private final List<DesktopBackend.Desktop> desktops = new java.util.ArrayList<>();
        private final java.util.BitSet archived = new java.util.BitSet();

        boolean matches(WorkbenchScope other) {
            if (other == null || desktops.size() != other.desktops.size() || !archived.equals(other.archived))
                return false;
            for (int i = 0; i < desktops.size(); i++) {
                DesktopBackend.Desktop a = desktops.get(i), b = other.desktops.get(i);
                if (!a.localId.equals(b.localId) || !a.hostId.equals(b.hostId) || !a.relay.equals(b.relay)
                    || !a.name.equals(b.name)) return false;
            }
            return true;
        }
    }

    private WorkbenchScope workbenchScope(List<DesktopBackend.Desktop> rows) {
        if (!projectionForeground || !showingSessions) return null;
        WorkbenchScope scope = new WorkbenchScope();
        for (DesktopBackend.Desktop row : rows) {
            if (selected != null && !selected.equals(row.localId)) continue;
            if (!canUseDesktop(row) || backend.state(row) != DesktopBackend.State.CATALOGUE_READY) return null;
            if (backend.archiveCatalogue(row)) scope.archived.set(scope.desktops.size());
            scope.desktops.add(row);
        }
        return scope.desktops.isEmpty() ? null : scope;
    }

    private void renderSessions(List<DesktopBackend.Desktop> rows, WorkbenchScope scope, SessionBrowser restore) {
        SessionBrowser browser = new SessionBrowser(rows, scope, restore);
        sessionBrowser = browser;
        home.enableWorkbenchPullRefresh(
            () -> sessionBrowser == browser && browser.canRefreshSelected(), browser::refreshSelected);
    }

    private final class SessionBrowser {
        private List<DesktopBackend.Desktop> rows;
        private WorkbenchScope renderedScope;
        private long scrollResultGeneration;
        private final Button scope;
        private final Button refreshButton;
        private final Button newButton;
        private final Button searchToggle;
        private final Button archives;
        private final Button[] lifecycleFilters;
        private WorkbenchFilter filter;
        private boolean searchOpen;
        private final EditText search;
        private final Button clear;
        private final LinearLayout searchRow;
        private final TextView searchCoverage;
        private final TextView sessionSection;
        private final LinearLayout toolbar;
        private final LinearLayout lifecycle;
        private final android.view.View toolbarDivider;
        private final android.view.View lifecycleDivider;
        private final LinearLayout results;
        private final WorkbenchFlatCatalogue<DesktopBackend.Desktop, NativeDesktopBackend.CatalogueRow>
            flatCatalogue = new WorkbenchFlatCatalogue<>();
        private boolean paintedFlat;

        SessionBrowser(List<DesktopBackend.Desktop> rows, WorkbenchScope renderedScope, SessionBrowser restore) {
            this.rows = rows;
            this.renderedScope = renderedScope;
            filter = restore == null ? restoredSessionFilter : restore.filter;
            restoredSessionFilter = WorkbenchFilter.ALL;
            searchOpen = restore != null && restore.searchOpen;
            toolbar = home.workbenchToolbar(content, true);
            scope = home.compactAction(toolbar, "全部电脑 ▾", true, () -> chooseSessionDevice(this.rows));
            home.workbenchScope(scope);
            searchToggle = home.compactAction(toolbar, "搜索", false, this::toggleSearch);
            home.compactIcon(searchToggle, MobileLineIcon.Mark.SEARCH, "搜索会话");
            refreshButton = home.compactAction(toolbar, "↻", false, this::refreshSelected);
            refreshButton.setContentDescription("刷新会话");
            newButton = home.compactAction(toolbar, "+", false, this::chooseLaunchDesktop);
            home.workbenchNew(newButton);
            toolbarDivider = home.rule(content);
            searchRow = new LinearLayout(MainActivity.this);
            searchRow.setGravity(android.view.Gravity.CENTER_VERTICAL);
            search = new EditText(MainActivity.this);
            search.setHint("搜索电脑或会话标题");
            search.setSingleLine(true);
            search.setSaveEnabled(false);
            search.setImportantForAutofill(android.view.View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS);
            search.setImeOptions(android.view.inputmethod.EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING);
            search.setFilters(new android.text.InputFilter[] { new android.text.InputFilter.LengthFilter(80) });
            if (searchOpen && restore != null) search.setText(restore.search.getText().toString());
            searchRow.addView(search, new LinearLayout.LayoutParams(0, -2, 1));
            clear = new Button(MainActivity.this);
            clear.setText("清除");
            clear.setContentDescription("清除会话搜索");
            clear.setMinHeight(Math.round(48 * getResources().getDisplayMetrics().density));
            clear.setOnClickListener(unused -> search.setText(""));
            searchRow.addView(clear);
            content.addView(searchRow);
            lifecycle = home.workbenchToolbar(content, false);
            lifecycleFilters = new Button[WorkbenchFilter.values().length];
            for (WorkbenchFilter value : WorkbenchFilter.values()) {
                lifecycleFilters[value.ordinal()] = home.compactAction(lifecycle, value.label(), false, () -> {
                    filter = value;
                    renderResults(false);
                    home.scroll.scrollTo(0, 0);
                });
            }
            android.view.View spacer = new android.view.View(MainActivity.this);
            lifecycle.addView(spacer, new LinearLayout.LayoutParams(0, 1, 1));
            archives = home.compactAction(lifecycle, "归档 ›", false, this::chooseArchiveDevice);
            archives.setContentDescription("选择电脑并查看归档会话");
            lifecycleDivider = home.rule(content);
            searchCoverage = home.body(content, "", 12);
            sessionSection = home.workbenchSection(content, "最近会话");
            results = new LinearLayout(MainActivity.this);
            results.setOrientation(LinearLayout.VERTICAL);
            content.addView(results);
            search.addTextChangedListener(new android.text.TextWatcher() {
                @Override public void beforeTextChanged(CharSequence value, int start, int count, int after) {}
                @Override public void onTextChanged(CharSequence value, int start, int before, int count) {
                    if (sessionBrowser == SessionBrowser.this) renderResults(false);
                }
                @Override public void afterTextChanged(android.text.Editable value) {}
            });
            renderResults(false);
        }

        private void toggleSearch() {
            searchOpen = !searchOpen;
            if (!searchOpen) {
                search.setText("");
                search.clearFocus();
                getSystemService(android.view.inputmethod.InputMethodManager.class)
                    .hideSoftInputFromWindow(search.getWindowToken(), 0);
            }
            setToolbarVisible(!rows.isEmpty());
            if (searchOpen) {
                search.requestFocus();
                search.post(() -> {
                    if (sessionBrowser == this && searchOpen)
                        getSystemService(android.view.inputmethod.InputMethodManager.class)
                            .showSoftInput(search, android.view.inputmethod.InputMethodManager.SHOW_IMPLICIT);
                });
            }
        }

        private boolean canLaunchRow(DesktopBackend.Desktop row) {
            return (selected == null || selected.equals(row.localId)) && canUseDesktop(row) && backend.canLaunch(row);
        }

        private void chooseLaunchDesktop() {
            if (!showingSessions || !projectionForeground) return;
            List<DesktopBackend.Desktop> choices = new java.util.ArrayList<>();
            for (DesktopBackend.Desktop row : rows) if (canLaunchRow(row)) choices.add(row);
            if (choices.isEmpty()) return;
            if (choices.size() == 1) { backend.loadSessionLauncher(choices.get(0), identities); return; }
            String[] names = choices.stream().map(row -> displayName(rows, row)).toArray(String[]::new);
            new AlertDialog.Builder(MainActivity.this).setTitle("选择在哪台电脑上新建")
                .setItems(names, (dialog, which) -> {
                    DesktopBackend.Desktop row = choices.get(which);
                    if (showingSessions && projectionForeground && canLaunchRow(row))
                        backend.loadSessionLauncher(row, identities);
                }).setNegativeButton("取消", null).show();
        }

        private void chooseArchiveDevice() {
            java.util.ArrayList<DesktopBackend.Desktop> candidates = new java.util.ArrayList<>();
            for (DesktopBackend.Desktop row : rows) {
                if (canRefreshRow(row)) candidates.add(row);
            }
            if (candidates.isEmpty()) return;
            if (candidates.size() == 1) {
                loadArchived(candidates.get(0));
                return;
            }
            String[] names = candidates.stream().map(row -> displayName(rows, row)).toArray(String[]::new);
            new AlertDialog.Builder(MainActivity.this).setTitle("查看哪台电脑的归档")
                .setItems(names, (dialog, which) -> {
                    DesktopBackend.Desktop row = candidates.get(which);
                    if (sessionBrowser == SessionBrowser.this && canRefreshRow(row)) loadArchived(row);
                }).setNegativeButton("取消", null).show();
        }

        private boolean canRefreshRow(DesktopBackend.Desktop row) {
            return (selected == null || selected.equals(row.localId)) && canUseDesktop(row) && canRefresh(backend.state(row));
        }

        private boolean canRefreshSelected() {
            return showingSessions && projectionForeground && rows.stream().anyMatch(this::canRefreshRow);
        }

        private void refreshSelected() {
            if (!canRefreshSelected()) return;
            for (DesktopBackend.Desktop row : rows) {
                if (!canRefreshRow(row)) continue;
                if (backend.archiveCatalogueRequested(row)) loadArchived(row);
                else refreshDesktop(row);
            }
        }

        void refresh() {
            try {
                rows = store.read();
                if (selected != null && rows.stream().noneMatch(row -> row.localId.equals(selected))) selected = null;
                lastHomeSelection = selected;
                renderedScope = workbenchScope(rows);
                renderResults(true);
            } catch (IOException denied) {
                rows = java.util.Collections.emptyList();
                renderedScope = null;
                scrollResultGeneration++;
                flatCatalogue.clear();
                setToolbarVisible(false);
                results.removeAllViews();
                LinearLayout card = home.card(results);
                home.title(card, "无法读取设备", 19, true);
                home.body(card, "未发起远程连接。", 15);
                home.action(card, "重试", true, this::refresh);
            }
        }

        private void setToolbarVisible(boolean visible) {
            int visibility = visible ? android.view.View.VISIBLE : android.view.View.GONE;
            toolbar.setVisibility(visibility);
            toolbarDivider.setVisibility(visibility);
            lifecycle.setVisibility(visibility);
            lifecycleDivider.setVisibility(visibility);
            sessionSection.setVisibility(visibility);
            scope.setVisibility(visibility);
            boolean canLaunch = visible && rows.stream().anyMatch(this::canLaunchRow);
            refreshButton.setVisibility(visible && !canLaunch && rows.stream().anyMatch(this::canRefreshRow)
                ? android.view.View.VISIBLE : android.view.View.GONE);
            newButton.setVisibility(canLaunch ? android.view.View.VISIBLE : android.view.View.GONE);
            searchToggle.setVisibility(visible ? android.view.View.VISIBLE : android.view.View.GONE);
            archives.setVisibility(visible ? android.view.View.VISIBLE : android.view.View.GONE);
            archives.setEnabled(visible && rows.stream().anyMatch(this::canRefreshRow));
            searchRow.setVisibility(visible && searchOpen ? android.view.View.VISIBLE : android.view.View.GONE);
            for (int i = 0; i < lifecycleFilters.length; i++) {
                Button tab = lifecycleFilters[i];
                tab.setVisibility(visible ? android.view.View.VISIBLE : android.view.View.GONE);
                home.workbenchFilter(tab, i == filter.ordinal());
            }
            if (!visible) searchCoverage.setVisibility(android.view.View.GONE);
        }

        private void renderSearchCoverage(String query, SessionSearchCoverage coverage) {
            if (query.isEmpty()) {
                searchCoverage.setVisibility(android.view.View.GONE);
                return;
            }
            StringBuilder text = new StringBuilder("只搜索已读取的标题和本机设备名称，不包含全部历史。");
            if (coverage.isPartial()) {
                appendCoverage(text, coverage.count(SessionSearchCoverage.Device.LOADING), " 台设备正在读取或连接");
                appendCoverage(text, coverage.count(SessionSearchCoverage.Device.NOT_CONNECTED), " 台设备未连接或列表不可用");
                appendCoverage(text, coverage.count(SessionSearchCoverage.Device.UNVERIFIED), " 台设备的配对凭据未验证");
                appendCoverage(text, coverage.count(SessionSearchCoverage.Device.ACTIVE_ONLY), " 台设备仅显示当前会话");
            }
            searchCoverage.setText(text);
            searchCoverage.setVisibility(android.view.View.VISIBLE);
        }

        private void appendCoverage(StringBuilder text, int count, String suffix) {
            if (count > 0) text.append('\n').append(count).append(suffix);
        }

        private boolean canRestoreScroll(RemoteHomeView page, long generation) {
            return active && projectionForeground && home == page && sessionBrowser == this
                && scrollResultGeneration == generation;
        }

        private void renderResults(boolean preserveScroll) {
            RemoteHomeView page = home;
            int savedScroll = page.scroll.getScrollY();
            setToolbarVisible(!rows.isEmpty());
            if (rows.isEmpty()) {
                scrollResultGeneration++;
                flatCatalogue.clear();
                results.removeAllViews();
                LinearLayout card = home.card(results);
                home.title(card, "还没有可查看的会话", 20, true);
                home.body(card, "先配对电脑，再按电脑上的共享授权查看会话。", 15);
                home.action(card, "去配对电脑", true, () -> navigateHome(false));
                return;
            }
            DesktopBackend.Desktop chosen = rows.stream().filter(row -> row.localId.equals(selected))
                .findFirst().orElse(null);
            scope.setText(chosen == null ? "全部电脑 ▾" : displayName(rows, chosen) + " ▾");
            scope.setContentDescription(chosen == null ? "筛选电脑：全部" : "筛选电脑：" + displayName(rows, chosen));
            boolean hasText = search.length() > 0;
            clear.setVisibility(hasText ? android.view.View.VISIBLE : android.view.View.GONE);
            String query = SessionTitleFilter.normalize(search.getText());
            List<WorkbenchFlatCatalogue.Source<DesktopBackend.Desktop, NativeDesktopBackend.CatalogueRow>> sources =
                projectionForeground ? flatCatalogueSources(chosen) : null;
            boolean flat = chosen == null && sources != null;
            boolean complete = !flat || sources.size() == rows.size();
            if (complete && paintedFlat == flat && flatCatalogue.alreadyPainted(sources, query, filter)) {
                if (!preserveScroll) scrollResultGeneration++;
                return;
            }
            long generation = ++scrollResultGeneration;
            if (sources == null) flatCatalogue.clear();
            results.removeAllViews();
            SessionSearchCoverage coverage = new SessionSearchCoverage();
            boolean matched = flat && renderGlobalCatalogue(sources, query, coverage);
            java.util.Set<Object> aggregateLocalIds = new java.util.HashSet<>();
            if (flat) for (WorkbenchFlatCatalogue.Source<?, ?> origin : sources)
                aggregateLocalIds.add(origin.localId);
            for (DesktopBackend.Desktop row : rows) {
                if (flat && aggregateLocalIds.contains(row.localId)) continue;
                if (selected != null && !selected.equals(row.localId)) continue;
                String name = displayName(rows, row);
                try { matched |= renderDesktop(results, row, name, query, coverage, filter); }
                catch (RuntimeException denied) {
                    sources = null;
                    flatCatalogue.clear();
                    coverage.add(SessionSearchCoverage.Device.NOT_CONNECTED);
                    if (!SessionTitleFilter.matches(query, name, null)) continue;
                    matched = true;
                    LinearLayout card = home.card(results);
                    home.title(card, name, 19, true);
                    home.body(card, "暂时无法读取，请返回设备页查看状态。", 15);
                }
            }
            renderSearchCoverage(query, coverage);
            if (!matched && !query.isEmpty()) {
                LinearLayout card = home.card(results);
                home.title(card, coverage.isPartial() ? "已读取的标题中没有匹配" : "没有匹配的会话", 19, true);
                home.body(card, "只搜索此范围内的电脑名称和当前可见的会话标题。", 15);
                home.action(card, "清除搜索", false, () -> search.setText(""));
            }
            if (sources != null && complete) {
                flatCatalogue.remember(sources, query, filter);
                paintedFlat = flat;
            } else flatCatalogue.forgetDisplay();
            if (preserveScroll && projectionForeground && savedScroll > 0) {
                page.scroll.post(() -> {
                    if (canRestoreScroll(page, generation) && query.equals(SessionTitleFilter.normalize(search.getText())))
                        page.scroll.scrollTo(0, savedScroll);
                });
            }
        }
        private List<WorkbenchFlatCatalogue.Source<DesktopBackend.Desktop, NativeDesktopBackend.CatalogueRow>>
                flatCatalogueSources(DesktopBackend.Desktop chosen) {
            List<WorkbenchFlatCatalogue.Source<DesktopBackend.Desktop, NativeDesktopBackend.CatalogueRow>> sources =
                new java.util.ArrayList<>(chosen == null ? rows.size() : 1);
            for (DesktopBackend.Desktop desktop : chosen == null ? rows : java.util.Collections.singletonList(chosen)) {
                if (!canUseDesktop(desktop) || backend.state(desktop) != DesktopBackend.State.CATALOGUE_READY
                    || backend.archiveCatalogue(desktop)) {
                    if (chosen != null) return null;
                    continue;
                }
                List<NativeDesktopBackend.CatalogueRow> published = backend.catalogueRows(desktop);
                if (!canUseDesktop(desktop) || backend.state(desktop) != DesktopBackend.State.CATALOGUE_READY
                    || backend.archiveCatalogue(desktop) || backend.catalogueRows(desktop) != published) {
                    if (chosen != null) return null;
                    continue;
                }
                sources.add(new WorkbenchFlatCatalogue.Source<>(desktop.localId, desktop.hostId, desktop.relay,
                    desktop, displayName(rows, desktop), published));
            }
            return sources.isEmpty() ? null : sources;
        }

        private boolean renderGlobalCatalogue(
                List<WorkbenchFlatCatalogue.Source<DesktopBackend.Desktop, NativeDesktopBackend.CatalogueRow>> sources,
                String query, SessionSearchCoverage coverage) {
            for (int i = 0; i < sources.size(); i++) coverage.add(SessionSearchCoverage.Device.LOADED);
            int matched = flatCatalogue.paint(sources, query, row -> filter.includes(row.lifecycle),
                row -> row.title, row -> "open".equals(row.lifecycle), row -> row.activityMs,
                (source, row) -> renderCatalogueEntry(results, source.desktop, source.name, row, false));
            if (matched == 0 && query.isEmpty()) home.body(results, "没有符合当前筛选的会话。", 13);
            return matched != 0;
        }
    }

    private void chooseSessionDevice(List<DesktopBackend.Desktop> rows) {
        String[] labels = new String[rows.size() + 1];
        labels[0] = "全部电脑";
        int checked = 0;
        for (int i = 0; i < rows.size(); i++) {
            labels[i + 1] = displayName(rows, rows.get(i));
            if (rows.get(i).localId.equals(selected)) checked = i + 1;
        }
        new AlertDialog.Builder(this).setTitle("会话范围")
            .setSingleChoiceItems(labels, checked, (dialog, which) -> {
                dialog.dismiss();
                select(which == 0 ? null : rows.get(which - 1).localId);
            }).setNegativeButton("取消", null).show();
    }

    private void select(UUID localId) {
        showingProjects = false;
        showingSettings = false;
        clearProjectPage();
        selected = localId;
        showingSessions = true;
        if (localId == null) getPreferences(MODE_PRIVATE).edit().remove("selected").apply();
        else getPreferences(MODE_PRIVATE).edit().putString("selected", localId.toString()).apply();
        loadInitialOrdinarySessions();
        schedulePreparingCatalogueRetry();
        render();
    }

    private String displayName(List<DesktopBackend.Desktop> rows, DesktopBackend.Desktop desktop) {
        // 兼容已经保存的旧版默认名，但不在首页露出身份摘要。
        return desktop.name.equals("电脑 " + desktop.hostId.substring(0, 8))
            ? "电脑 " + (rows.indexOf(desktop) + 1) : desktop.name;
    }

    private boolean canUseDesktop(DesktopBackend.Desktop desktop) {
        return backend != null && backend.verified(desktop);
    }

    private boolean canRefresh(DesktopBackend.State state) {
        return state == DesktopBackend.State.DISCONNECTED || state == DesktopBackend.State.UNAVAILABLE
            || state == DesktopBackend.State.CATALOGUE_READY
            || state == DesktopBackend.State.CATALOGUE_PREPARING;
    }

    private boolean canAutomaticallyReadCatalogue(DesktopBackend.Desktop desktop) {
        if (selected != null && !selected.equals(desktop.localId)) return false;
        UUID projectTarget = showingProjects && projectDesktop != null
            && backend.readingProjects(projectDesktop) ? projectDesktop.localId : null;
        return !backend.archiveCatalogueRequested(desktop)
            && SharedCatalogueProgress.mayStartAutomaticRead(desktop.localId, projectTarget);
    }

    private List<DesktopBackend.Desktop> ordinaryReadOrder() throws IOException {
        List<DesktopBackend.Desktop> rows = store.read();
        if (selected == null) return rows;
        for (int i = 1; i < rows.size(); i++) {
            if (rows.get(i).localId.equals(selected)) {
                List<DesktopBackend.Desktop> ordered = new java.util.ArrayList<>(rows);
                ordered.add(0, ordered.remove(i));
                return ordered;
            }
        }
        return rows;
    }

    private void loadInitialOrdinarySessions() {
        if (!active || !projectionForeground || backend == null || controlPanel != null) return;
        try {
            for (DesktopBackend.Desktop row : ordinaryReadOrder()) {
                if (canUseDesktop(row) && canAutomaticallyReadCatalogue(row)
                        && backend.state(row) == DesktopBackend.State.DISCONNECTED
                        && initialSessionLoads.add(row.localId)) readOrdinaryAutomatically(row);
            }
        } catch (IOException ignored) {
            // 设备页继续展示现有的本地读取失败提示。
        }
    }

    private void retryOrdinarySessionsWhileForeground() {
        if (!active || !projectionForeground) return;
        restoreInitialDevices();
        if (backend != null && controlPanel == null) {
            try {
                for (DesktopBackend.Desktop row : ordinaryReadOrder()) {
                    if (!canUseDesktop(row) || !canAutomaticallyReadCatalogue(row)
                            || !initialSessionLoads.contains(row.localId)) continue;
                    DesktopBackend.State state = backend.state(row);
                    if (state == DesktopBackend.State.DISCONNECTED
                            || state == DesktopBackend.State.UNAVAILABLE) readOrdinaryAutomatically(row);
                    else if (state == DesktopBackend.State.CATALOGUE_PREPARING
                            && preparingRetries.getOrDefault(row.localId, 0) >= MAX_PREPARING_RETRIES)
                        readOrdinaryAutomatically(row);
                }
            } catch (IOException ignored) {
                // 不从读失败的索引推断设备或授权。
            }
        }
        sessionRetryHandler.postDelayed(retryOrdinarySessions, ORDINARY_RETRY_MS);
    }

    private void schedulePreparingCatalogueRetry() {
        if (!active || !projectionForeground || backend == null || controlPanel != null) return;
        try {
            boolean pending = false;
            java.util.Set<UUID> inProgress = new java.util.HashSet<>();
            for (DesktopBackend.Desktop row : store.read()) {
                if (!canUseDesktop(row)) continue;
                DesktopBackend.State state = backend.state(row);
                boolean failedOrdinary = backend.ordinaryCatalogueReadFailed(row);
                // Preserve the budget across each asynchronous retry's loading transition.
                if (state == DesktopBackend.State.LOADING_SHARES
                        || state == DesktopBackend.State.CATALOGUE_PREPARING || failedOrdinary) inProgress.add(row.localId);
                if (canAutomaticallyReadCatalogue(row) && SharedCatalogueProgress.mayRetryAutomatically(
                        state == DesktopBackend.State.CATALOGUE_PREPARING, failedOrdinary,
                        preparingRetries.getOrDefault(row.localId, 0))) pending = true;
            }
            preparingRetries.keySet().retainAll(inProgress);
            if (pending && !sessionRetryHandler.hasCallbacks(retryPreparingCatalogues))
                sessionRetryHandler.postDelayed(retryPreparingCatalogues, PREPARING_RETRY_MS);
        } catch (IOException ignored) {
            // An unreadable device index is not grounds for a retry.
        }
    }

    private void retryPreparingCataloguesWhileForeground() {
        if (!active || !projectionForeground || backend == null || controlPanel != null) return;
        try {
            for (DesktopBackend.Desktop row : ordinaryReadOrder()) {
                if (!canUseDesktop(row) || !canAutomaticallyReadCatalogue(row)) continue;
                int attempts = preparingRetries.getOrDefault(row.localId, 0);
                if (!SharedCatalogueProgress.mayRetryAutomatically(
                        backend.state(row) == DesktopBackend.State.CATALOGUE_PREPARING,
                        backend.ordinaryCatalogueReadFailed(row), attempts)) continue;
                preparingRetries.put(row.localId, attempts + 1);
                readOrdinaryAutomatically(row);
            }
        } catch (IOException ignored) {
            // An unreadable device index is not grounds for a retry.
        }
    }

    private void readOrdinaryAutomatically(DesktopBackend.Desktop desktop) {
        long epoch = catalogueForegroundEpoch;
        backend.loadOrdinaryAutomatically(desktop, identities, () -> epoch == catalogueForegroundEpoch);
    }

    private void refreshDesktop(DesktopBackend.Desktop desktop) {
        if (canUseDesktop(desktop) && canRefresh(backend.state(desktop))) backend.loadShares(desktop, identities);
    }

    private void loadArchived(DesktopBackend.Desktop desktop) {
        if (canUseDesktop(desktop) && canRefresh(backend.state(desktop)))
            backend.loadShares(desktop, identities, true);
    }

    private boolean isEngaged(DesktopBackend.State state) {
        return state == DesktopBackend.State.OBSERVING || state == DesktopBackend.State.CONTROLLING
            || state == DesktopBackend.State.MANAGEMENT_VIEWING;
    }

    private SharedCatalogueProgress catalogueProgress(DesktopBackend.State state, UUID desktop) {
        return SharedCatalogueProgress.forRead(state == DesktopBackend.State.CATALOGUE_PREPARING,
            preparingRetries.getOrDefault(desktop, 0));
    }

    private String deviceStatus(DesktopBackend.State state, UUID desktop) {
        if (state == DesktopBackend.State.LOADING_SHARES || state == DesktopBackend.State.CATALOGUE_PREPARING)
            return catalogueProgress(state, desktop).label;
        return state == DesktopBackend.State.DISCONNECTED ? "已配对 · 未连接" : label(state);
    }

    private SessionSearchCoverage.Device searchCoverageFor(DesktopBackend.State state) {
        switch (state) {
            case SHARES_READY:
            case CATALOGUE_READY:
            case LAUNCH_READY:
            case MANAGEMENT_READY:
                return SessionSearchCoverage.Device.LOADED;
            case OBSERVING:
            case CONTROLLING:
            case MANAGEMENT_VIEWING:
                return SessionSearchCoverage.Device.ACTIVE_ONLY;
            case WAITING_FOR_DESKTOP:
            case CATALOGUE_PREPARING:
            case LOADING_SHARES:
            case AWAITING_OBSERVER:
            case MANAGEMENT_WAITING:
                return SessionSearchCoverage.Device.LOADING;
            default:
                return SessionSearchCoverage.Device.NOT_CONNECTED;
        }
    }

    private void renderCompactCatalogue(LinearLayout target, DesktopBackend.Desktop desktop, String name,
            String query, WorkbenchFilter filter, List<NativeDesktopBackend.CatalogueRow> catalogue) {
        boolean archived = backend.archiveCatalogue(desktop);
        LinearLayout header = home.compactToolbar(target);
        home.compactHeading(header, archived ? name + " · 归档（只读）" : name);
        Button actions = home.compactAction(header, "⋯", false, () -> {});
        actions.setContentDescription("会话列表操作：" + name);
        actions.setOnClickListener(anchor -> {
            PopupMenu menu = new PopupMenu(this, anchor);
            menu.getMenu().add(0, 1, 0, "管理会话");
            menu.getMenu().add(0, 2, 0, "管理归档");
            menu.getMenu().add(0, 3, 0, "查看普通会话");
            menu.getMenu().add(0, 4, 0, archived ? "刷新归档" : "查看归档");
            menu.setOnMenuItemClickListener(item -> {
                if (!canUseDesktop(desktop) || backend.state(desktop) != DesktopBackend.State.CATALOGUE_READY)
                    return false;
                switch (item.getItemId()) {
                    case 1: backend.loadManagement(desktop, identities); return true;
                    case 2: backend.loadArchivedManagement(desktop, identities); return true;
                    case 3: refreshDesktop(desktop); return true;
                    case 4: loadArchived(desktop); return true;
                    default: return false;
                }
            });
            menu.show();
        });
        home.rule(target);
        int count = 0;
        boolean nameMatches = SessionTitleFilter.matches(query, name, null);
        for (NativeDesktopBackend.CatalogueRow row : catalogue) {
            if ((!archived && !filter.includes(row.lifecycle))
                    || !(nameMatches || SessionTitleFilter.matches(query, null, row.title)))
                continue;
            renderCatalogueEntry(target, desktop, name, row, archived);
            count++;
        }
        if (count == 0) home.body(target, archived ? "没有可查看的归档会话。" :
            "没有符合当前筛选的会话。", 13);
    }

    private void renderCatalogueEntry(LinearLayout target, DesktopBackend.Desktop desktop, String name,
            NativeDesktopBackend.CatalogueRow row, boolean archived) {
        boolean open = "open".equals(row.lifecycle);
        String state = WorkbenchFilter.displayLabel(row.lifecycle);
        Runnable openHistory = row.readable() ? () -> {
            if (currentCatalogueActionTarget(desktop, row)) openTranscript(desktop, row);
        } : null;
        Runnable actions = !archived && row.manageable() ? () -> {
            if (currentCatalogueActionTarget(desktop, row)) showCatalogueActions(desktop, name, row);
        } : openHistory;
        home.compactSession(target, row.title, sessionLocation(name, row), row.provider, state, open,
            openHistory, actions);
    }

    private String sessionLocation(String host, NativeDesktopBackend.CatalogueRow row) {
        String provider = RemoteHomeView.providerName(row.provider);
        return host + (row.project == null ? "" : " · " + row.project) + (provider.isEmpty() ? "" : " · " + provider);
    }

    private void showCatalogueActions(DesktopBackend.Desktop desktop, String name,
            NativeDesktopBackend.CatalogueRow row) {
        boolean open = "open".equals(row.lifecycle);
        List<MobileSessionActions> actions = open
            ? MobileSessionActions.forOpenCatalogue(row.manageable(), row.readable())
            : MobileSessionActions.forClosedCatalogue(row.manageable(), row.readable());
        home.sessionSheet(row.title, sessionLocation(name, row) + " · " + WorkbenchFilter.displayLabel(row.lifecycle), actions, action -> {
                if (!currentCatalogueActionTarget(desktop, row)) return;
                switch (action) {
                    case READ_HISTORY: openTranscript(desktop, row); break;
                    case RESUME_CLOSED:
                    case CONTINUE_WRITABLE:
                    case ARCHIVE:
                        dispatchCatalogueAction(desktop, row, action, null); break;
                    case CLOSE:
                        confirmSessionClose(name, row.title, () ->
                            dispatchCatalogueAction(desktop, row, action, null));
                        break;
                    case RENAME:
                        askSessionTitle(row.title, title ->
                            dispatchCatalogueAction(desktop, row, action, title));
                        break;
                }
            });
    }

    private boolean currentCatalogueActionTarget(DesktopBackend.Desktop desktop, NativeDesktopBackend.CatalogueRow row) {
        if (!active || !showingSessions || !projectionForeground || !canUseDesktop(desktop)) return false;
        if (backend.catalogueRows(desktop).contains(row)) return true;
        showCatalogueActionNotDispatched(desktop);
        return false;
    }

    private void showCatalogueActionNotDispatched(DesktopBackend.Desktop desktop) {
        if (!active || !showingSessions || !projectionForeground || !canUseDesktop(desktop)) return;
        android.widget.Toast.makeText(this, "会话已变化或列表正在刷新。操作未执行，请刷新列表后重选。",
            android.widget.Toast.LENGTH_LONG).show();
    }

    private void dispatchCatalogueAction(DesktopBackend.Desktop desktop, NativeDesktopBackend.CatalogueRow row,
            MobileSessionActions action, String title) {
        if (!currentCatalogueActionTarget(desktop, row)) return;
        long epoch = catalogueForegroundEpoch;
        UUID scope = selected;
        backend.executeCatalogueAction(desktop, identities, row, action, title, () -> {
            if (epoch == catalogueForegroundEpoch && java.util.Objects.equals(scope, selected))
                showCatalogueActionNotDispatched(desktop);
            if (active && showingSessions && projectionForeground && controlPanel == null
                    && epoch == catalogueForegroundEpoch && java.util.Objects.equals(scope, selected)
                    && canUseDesktop(desktop) && canAutomaticallyReadCatalogue(desktop)
                    && backend.state(desktop) == DesktopBackend.State.DISCONNECTED)
                readOrdinaryAutomatically(desktop);
        });
    }

    private void openTranscript(DesktopBackend.Desktop desktop, NativeDesktopBackend.CatalogueRow row) {
        closeTranscript();
        LinearLayout entries = new LinearLayout(this);
        entries.setOrientation(LinearLayout.VERTICAL);
        entries.setSaveEnabled(false);
        ScrollView scroll = pairingDialogContent(entries);
        scroll.setSaveEnabled(false);
        LinearLayout panel = new LinearLayout(this);
        panel.setOrientation(LinearLayout.VERTICAL);
        TextView notice = home.body(panel, "", 14);
        notice.setSaveEnabled(false);
        notice.setAccessibilityLiveRegion(android.view.View.ACCESSIBILITY_LIVE_REGION_POLITE);
        Button refresh = home.action(panel, "刷新列表", false, () -> {});
        refresh.setVisibility(android.view.View.GONE);
        panel.addView(scroll, new LinearLayout.LayoutParams(-1, -2));
        AlertDialog dialog = new AlertDialog.Builder(this).setTitle(row.title).setView(panel)
            .setNegativeButton("关闭", null).setNeutralButton("上一页", null)
            .setPositiveButton("下一页", null).create();
        transcriptDialog = dialog;
        transcriptDesktop = desktop;
        boolean archived = backend.archiveCatalogue(desktop);
        suspendTranscript = () -> {
            suspendTranscript = null;
            backend.cancelHistory(desktop);
            entries.removeAllViews();
            dialog.setTitle("会话历史");
            notice.setVisibility(android.view.View.VISIBLE);
            notice.setText("与电脑的连接暂不可用。重新读取会话列表后，再打开这段会话。");
            dialog.getButton(AlertDialog.BUTTON_NEUTRAL).setEnabled(false);
            dialog.getButton(AlertDialog.BUTTON_POSITIVE).setEnabled(false);
            refresh.setOnClickListener(v -> refreshTranscriptCatalogue(dialog, desktop, archived));
            refresh.setVisibility(android.view.View.VISIBLE);
        };
        dialog.setOnDismissListener(ignored -> {
            entries.removeAllViews();
            if (transcriptDialog == dialog) {
                transcriptDialog = null;
                transcriptDesktop = null;
                suspendTranscript = null;
                if (backend != null) backend.cancelHistory(desktop);
            }
        });
        if (dialog.getWindow() != null)
            dialog.getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        dialog.show();
        requestTranscriptPage(dialog, scroll, entries, notice, refresh, desktop, row, 0, -1);
    }

    private void closeTranscript() {
        AlertDialog dialog = transcriptDialog;
        if (dialog == null) return;
        DesktopBackend.Desktop desktop = transcriptDesktop;
        transcriptDialog = null;
        transcriptDesktop = null;
        suspendTranscript = null;
        if (backend != null && desktop != null) backend.cancelHistory(desktop);
        dialog.dismiss();
    }

    private void requestTranscriptPage(AlertDialog dialog, ScrollView scroll, LinearLayout entries, TextView notice,
            Button refresh, DesktopBackend.Desktop desktop, NativeDesktopBackend.CatalogueRow row,
            int offset, int displayedOffset) {
        if (transcriptDialog != dialog || !projectionForeground || !canUseDesktop(desktop)) return;
        boolean archived = backend.archiveCatalogue(desktop);
        Button previous = dialog.getButton(AlertDialog.BUTTON_NEUTRAL);
        Button next = dialog.getButton(AlertDialog.BUTTON_POSITIVE);
        previous.setText("上一页");
        previous.setEnabled(false);
        next.setEnabled(false);
        refresh.setVisibility(android.view.View.GONE);
        notice.setVisibility(android.view.View.VISIBLE);
        notice.setText("正在读取这段会话…");
        backend.readHistory(desktop, identities, row, offset, page -> {
            if (transcriptDialog != dialog || !dialog.isShowing() || !projectionForeground) return;
            if (suspendTranscript == null) return;
            if (!canUseDesktop(desktop) || backend.state(desktop) != DesktopBackend.State.CATALOGUE_READY) {
                entries.removeAllViews();
                notice.setText("暂无法读取。请关闭窗口，刷新会话列表后重试。");
                return;
            }
            if (page == null) {
                notice.setText("未能读取。检查电脑连接，或刷新列表后重试。");
                next.setEnabled(true);
                next.setText("重试");
                next.setOnClickListener(v -> requestTranscriptPage(dialog, scroll, entries, notice,
                    refresh, desktop, row, offset, displayedOffset));
                previous.setEnabled(displayedOffset > 0);
                previous.setOnClickListener(v -> requestTranscriptPage(dialog, scroll, entries, notice,
                    refresh, desktop, row, displayedOffset - NativeDesktopBackend.HISTORY_PAGE_SIZE, displayedOffset));
                refresh.setOnClickListener(v -> refreshTranscriptCatalogue(dialog, desktop, archived));
                refresh.setVisibility(android.view.View.VISIBLE);
                return;
            }
            entries.removeAllViews();
            scroll.scrollTo(0, 0);
            notice.setVisibility(android.view.View.GONE);
            if (page.messages.isEmpty()) home.body(entries, "此页没有可显示的消息。", 14);
            for (NativeDesktopBackend.HistoryMessage message : page.messages)
                home.conversationMessage(entries, message.assistant, message.text, message.truncated);
            previous.setEnabled(offset > 0);
            previous.setOnClickListener(v -> requestTranscriptPage(dialog, scroll, entries, notice,
                refresh, desktop, row, offset - NativeDesktopBackend.HISTORY_PAGE_SIZE, offset));
            next.setText("下一页");
            next.setEnabled(page.hasMore);
            next.setOnClickListener(v -> requestTranscriptPage(dialog, scroll, entries, notice,
                refresh, desktop, row, offset + NativeDesktopBackend.HISTORY_PAGE_SIZE, offset));
        });
    }

    private void refreshTranscriptCatalogue(AlertDialog dialog, DesktopBackend.Desktop desktop, boolean archived) {
        if (transcriptDialog != dialog || !projectionForeground || !showingSessions
                || !canUseDesktop(desktop)) return;
        closeTranscript();
        if (archived) loadArchived(desktop);
        else refreshDesktop(desktop);
    }

    private boolean renderDesktop(LinearLayout target, DesktopBackend.Desktop desktop, String name,
            String query, SessionSearchCoverage coverage, WorkbenchFilter filter) {
        boolean nameMatches = SessionTitleFilter.matches(query, name, null);
        if (!canUseDesktop(desktop)) {
            coverage.add(SessionSearchCoverage.Device.UNVERIFIED);
            if (!nameMatches) return false;
            LinearLayout card = home.card(target);
            home.title(card, name, 20, true);
            boolean checking = restoringDevices || desktop.localId.equals(recheckingSavedDesktop);
            home.status(card, checking ? "正在验证本机配对凭据…" : "已保存 · 配对凭据尚未验证", checking);
            if (backend != null && !checking)
                home.action(card, "前往设备验证配对", false, () -> navigateHome(false));
            return true;
        }
        DesktopBackend.State state = backend.state(desktop);
        List<DesktopBackend.Offer> offers = state == DesktopBackend.State.SHARES_READY
            ? backend.shareOffers(desktop) : java.util.Collections.emptyList();
        List<DesktopBackend.Session> snapshots = state == DesktopBackend.State.OBSERVING
            ? backend.observerSessions(desktop) : java.util.Collections.emptyList();
        List<NativeDesktopBackend.CatalogueRow> catalogue = backend.catalogueRows(desktop);
        List<NativeDesktopBackend.ManagementItem> manageable = backend.managementRows(desktop);
        boolean matched = nameMatches
            || manageable.stream().anyMatch(row -> SessionTitleFilter.matchesTitle(query, row.title))
            || catalogue.stream().anyMatch(row -> SessionTitleFilter.matchesTitle(query, row.title))
            || offers.stream().anyMatch(offer -> SessionTitleFilter.matchesTitle(query, offer.label))
            || snapshots.stream().anyMatch(session -> SessionTitleFilter.matchesTitle(query, session.title));
        boolean hasLiveAction = isEngaged(state) || state == DesktopBackend.State.LOADING_SHARES
            || state == DesktopBackend.State.AWAITING_OBSERVER
            || state == DesktopBackend.State.MANAGEMENT_READY || state == DesktopBackend.State.LAUNCH_READY
            || state == DesktopBackend.State.MANAGEMENT_WAITING;
        SessionSearchCoverage.Device coverageState = searchCoverageFor(state);
        if (!matched && !hasLiveAction) {
            coverage.add(coverageState);
            return false;
        }

        if (state == DesktopBackend.State.CATALOGUE_READY) {
            renderCompactCatalogue(target, desktop, name, query, filter, catalogue);
            coverage.add(coverageState);
            return matched;
        }
        LinearLayout card = home.card(target);
        home.title(card, name, 20, true);
        home.status(card, deviceStatus(state, desktop.localId), isEngaged(state));
        switch (state) {
            case LAUNCH_READY:
                List<NativeDesktopBackend.LaunchChoice> launches = backend.launchChoices(desktop);
                if (launches.isEmpty()) home.body(card, "这台电脑没有可新建的项目和 CLI 配置。", 15);
                for (NativeDesktopBackend.LaunchChoice choice : launches)
                    home.action(card, choice.label(), false, () -> {
                        if (showingSessions && projectionForeground && canUseDesktop(desktop))
                            backend.chooseLaunch(desktop, choice);
                    });
                home.action(card, "取消新建", false, () -> backend.disconnectObserver(desktop));
                break;
            case MANAGEMENT_READY:
                NativeDesktopBackend.ManagementItem requested = backend.takeRequestedManagementRow(desktop);
                if (requested != null) target.post(() -> {
                    if (showingSessions && projectionForeground && isCurrentManaged(desktop, requested))
                        showManagedActions(desktop, name, requested);
                });
                if (manageable.isEmpty()) home.body(card, backend.managementArchived(desktop)
                    ? "没有可管理的归档会话" : "没有可管理的会话", 15);
                for (boolean archived : new boolean[]{false, true}) {
                    boolean heading = false;
                    for (NativeDesktopBackend.ManagementItem row : manageable) {
                        if (row.archived != archived || (!nameMatches && !SessionTitleFilter.matchesTitle(query, row.title))) continue;
                        if (!heading) {
                            home.title(card, archived ? "归档会话" : "普通会话", 16, true);
                            heading = true;
                        }
                        boolean open = "open".equals(row.lifecycle);
                        home.compactSession(card, row.title, archived ? "已归档" : open ? "打开" : "已关闭",
                            open, () -> showManagedActions(desktop, name, row));
                    }
                }
                home.action(card, "关闭管理", false, () -> backend.disconnectObserver(desktop));
                break;
            case MANAGEMENT_VIEWING:
                home.action(card, "退出查看", false, () -> backend.disconnectObserver(desktop));
                home.body(card, "正在查看原会话 · 只读", 15);
                String projection = projectionForeground ? backend.managementProjection(desktop) : null;
                if (projection != null) {
                    android.widget.HorizontalScrollView grid = new android.widget.HorizontalScrollView(this);
                    grid.setSaveEnabled(false);
                    card.addView(grid);
                    TextView viewport = new TextView(this);
                    viewport.setSaveEnabled(false);
                    viewport.setTypeface(android.graphics.Typeface.MONOSPACE);
                    viewport.setTextSize(14);
                    viewport.setText(projection);
                    grid.addView(viewport);
                    managementViewports.put(desktop.localId, viewport);
                }
                break;
            case MANAGEMENT_WAITING:
                home.body(card, "正在等待桌面处理", 15);
                home.action(card, "断开", false, () -> backend.disconnectObserver(desktop));
                break;
            case DISCONNECTED:
            case UNAVAILABLE:
                String receipt = MobileManagementReceipt.message(backend.managementOutcome(desktop));
                if (receipt != null) home.body(card, receipt, 15);
                home.action(card, "管理会话", false, () -> backend.loadManagement(desktop, identities));
                home.action(card, "管理归档", false, () -> backend.loadArchivedManagement(desktop, identities));
                home.body(card, "刷新以检查这台电脑可用的会话。", 15);
                home.action(card, "刷新这台电脑", false, () -> refreshDesktop(desktop));
                home.action(card, "查看归档", false, () -> loadArchived(desktop));
                break;
            case CATALOGUE_PREPARING:
                if (backend.archiveCatalogueRequested(desktop)) {
                    home.body(card, "归档列表尚未准备好。", 14);
                    home.action(card, "重试归档", false, () -> loadArchived(desktop));
                    home.action(card, "查看普通会话", false, () -> refreshDesktop(desktop));
                    break;
                }
                if (catalogueProgress(state, desktop.localId) == SharedCatalogueProgress.STILL_WAITING)
                    home.body(card, "暂未收到会话列表。请确认桌面端在线后刷新，无需重新配对。", 14);
                home.action(card, "刷新这台电脑", false, () -> refreshDesktop(desktop));
                break;

            case SHARES_READY:
                if (offers.isEmpty()) home.body(card, "没有可查看的会话。请检查电脑上的共享设置。", 15);
                for (DesktopBackend.Offer offer : offers) {
                    if (!nameMatches && !SessionTitleFilter.matchesTitle(query, offer.label)) continue;
                    boolean controller = offer.role == DesktopBackend.Role.CONTROLLER;
                    home.title(card, offer.label, 16, false);
                    home.action(card, controller ? "请求控制" : "查看快照", true,
                        () -> backend.chooseShare(desktop, offer)).setContentDescription(
                            (controller ? "请求控制 " : "查看快照 ") + offer.label + "，" + name);
                }
                home.action(card, "关闭会话列表", false, () -> backend.disconnectObserver(desktop));
                break;
            case CONTROLLING:
                if (backend.takeAutoOpenControl(desktop)) target.post(() -> {
                    if (showingSessions && projectionForeground && controlPanel == null) openControl(desktop, name);
                });
                home.action(card, "打开控制台", true, () -> openControl(desktop, name));
                home.action(card, "停止控制", false, () -> backend.disconnectObserver(desktop));
                break;
            case LOADING_SHARES:
            case AWAITING_OBSERVER:
                home.action(card, "取消", false, () -> backend.disconnectObserver(desktop));
                break;
            case OBSERVING:
                home.action(card, "停止查看", false, () -> backend.disconnectObserver(desktop));
                for (DesktopBackend.Session session : snapshots) {
                    if (!nameMatches && !SessionTitleFilter.matchesTitle(query, session.title)) continue;
                    // 来源始终与所属电脑绑定，不按会话 ID 跨主机合并。
                    home.title(card, session.title, 16, true);
                    home.body(card, "仅当前快照，不会自动更新。", 14);
                    TextView snapshot = home.title(card, session.text, 14, false);
                    snapshot.setTypeface(android.graphics.Typeface.MONOSPACE);
                }
                break;
            default:
                break;
        }
        coverage.add(coverageState);
        return matched;
    }

    private boolean isCurrentManaged(DesktopBackend.Desktop desktop, NativeDesktopBackend.ManagementItem row) {
        return canUseDesktop(desktop) && backend.managementRows(desktop).contains(row);
    }

    private void showManagedActions(DesktopBackend.Desktop desktop, String device,
            NativeDesktopBackend.ManagementItem row) {
        if (!isCurrentManaged(desktop, row)) return;
        List<MobileSessionActions> actions = MobileSessionActions.forState(row.archived, row.lifecycle,
            backend.canControlManagement(desktop, row));
        if (actions.isEmpty()) return;
        String state = row.archived ? "已归档" : "open".equals(row.lifecycle) ? "打开" : "已关闭";
        home.sessionSheet(row.title, device + " · " + state, actions, action -> {
            if (!isCurrentManaged(desktop, row)) {
                new AlertDialog.Builder(this).setMessage("当前会话的管理权限或状态已变更，请重新打开管理列表。")
                    .setPositiveButton("知道了", null).show();
                return;
            }
            switch (action) {
                case CONTINUE_WRITABLE: backend.controlManagementRun(desktop, row); break;
                case RECONNECT_READ_ONLY: backend.reconnectManagementRun(desktop, row); break;
                case RENAME: editManagedTitle(desktop, row); break;
                case CLOSE: confirmManagedClose(desktop, device, row); break;
                case ARCHIVE:
                case RESTORE: backend.changeManagementArchive(desktop, row); break;
            }
        });
    }

    private void confirmManagedClose(DesktopBackend.Desktop desktop, String device,
            NativeDesktopBackend.ManagementItem row) {
        confirmSessionClose(device, row.title, () -> backend.closeManagementRun(desktop, row));
    }

    private void confirmSessionClose(String device, String title, Runnable close) {
        new AlertDialog.Builder(this).setTitle("关闭会话？")
            .setMessage("电脑：" + device + "\n会话：" + title + "\n关闭会结束该会话，历史会保留。")
            .setNegativeButton("取消", null)
            .setPositiveButton("关闭会话", (dialog, which) -> close.run())
            .show();
    }

    private void editManagedTitle(DesktopBackend.Desktop desktop, NativeDesktopBackend.ManagementItem row) {
        askSessionTitle(row.title, title -> backend.renameManagement(desktop, row, title));
    }

    private void askSessionTitle(String original, java.util.function.Consumer<String> apply) {
        android.widget.EditText title = new android.widget.EditText(this);
        title.setSingleLine(true);
        title.setText(original);
        title.selectAll();
        AlertDialog dialog = new AlertDialog.Builder(this).setTitle("改名").setView(title)
            .setNegativeButton("取消", null)
            .setPositiveButton("保存", null).create();
        dialog.setOnShowListener(unused -> dialog.getButton(AlertDialog.BUTTON_POSITIVE)
            .setOnClickListener(view -> {
                String value = title.getText().toString().trim();
                if (value.isEmpty()) {
                    title.setError("会话名称不能为空。");
                    return;
                }
                if (value.getBytes(java.nio.charset.StandardCharsets.UTF_8).length > 256) {
                    title.setError("会话名称太长，请缩短后保存（最多 256 字节）。");
                    return;
                }
                dialog.dismiss();
                apply.accept(value);
            }));
        dialog.show();
    }

    private void openControl(DesktopBackend.Desktop desktop, String source) {
        long exact = backend.controlHandle(desktop);
        if (exact == 0) return;
        controlDesktop = desktop;
        controlHandle = exact;
        String title = backend.controlTitle(desktop), details = backend.controlContext(desktop);
        String subtitle = source + (details.isEmpty() ? "" : " · " + details);
        controlPanel = new TerminalControlPanel(this, title.isEmpty() ? source : title,
            title.isEmpty() && details.isEmpty() ? null : subtitle, useDarkPalette(),
            java.util.EnumSet.allOf(TerminalControlPanel.Key.class), new TerminalControlPanel.Actions() {
                @Override public void send(String text, TerminalControlPanel.Completion done) {
                    backend.sendControl(desktop, exact, text, null, done);
                }
                @Override public void key(TerminalControlPanel.Key key, TerminalControlPanel.Completion done) {
                    backend.sendControl(desktop, exact, null, key, done);
                }
                @Override public void leave() { leaveControl(true); }
                @Override public boolean chooseDialogue(int offset) {
                    return backend.changeDialogue(desktop, exact, offset);
                }
            });
        setContentView(controlPanel);
        controlPanel.requestApplyInsets();
        updateConnectionViews();
    }

    private void updateManagementProjection(DesktopBackend.Desktop desktop) {
        if (!projectionForeground || !showingSessions) return;
        TextView viewport = managementViewports.get(desktop.localId);
        if (viewport == null) return;
        if (!viewport.isAttachedToWindow()) {
            managementViewports.remove(desktop.localId);
            return;
        }
        String frame = backend.managementProjection(desktop);
        viewport.setText(frame == null ? "" : frame);
    }

    private void updateConnectionViews() {
        loadInitialOrdinarySessions();
        schedulePreparingCatalogueRetry();
        if (controlPanel == null) { render(); return; }
        DesktopBackend.Desktop desktop = controlDesktop;
        long original = controlHandle;
        if (backend.controlHandle(desktop) != original) {
            DesktopBackend.State last = backend.state(desktop);
            boolean unconfirmed = controlPanel.hasUnconfirmedInput();
            leaveControl(false);
            showControlEnded(desktop, last, unconfirmed);
            return;
        }
        List<DesktopBackend.Session> updates = backend.observerSessions(desktop);
        DesktopBackend.Session frame = updates.isEmpty() ? null : updates.get(0);
        boolean ready = backend.controllerReady(desktop, original);
        controlPanel.update(frame == null ? "" : frame.text, ready, ready ? "已连接，可以输入" : "正在同步桌面终端…");
        controlPanel.updateDialogue(backend.dialogueEligible(desktop, original), backend.dialogue(desktop, original));
        if (controlPanel.showingOriginalTerminal() && frame != null && frame.frameId > 0)
            backend.confirmDisplayedFrame(desktop, original, frame.frameId);
    }

    private void showControlEnded(DesktopBackend.Desktop desktop, DesktopBackend.State last,
            boolean unconfirmed) {
        if (!active || isFinishing()) return;
        boolean revoked = last == DesktopBackend.State.REVOKED;
        String message = revoked
            ? "这台电脑已撤销控制权限。需要在电脑上重新授权。"
            : last == DesktopBackend.State.DISCONNECTED
                ? "与这台电脑的连接已断开。可以重新读取共享会话。"
                : "暂时无法继续控制。请检查网络、电脑是否在线，以及电脑是否仍允许共享。";
        AlertDialog.Builder dialog = new AlertDialog.Builder(this)
            .setTitle(revoked ? "权限已撤销" : "控制连接已结束")
            .setMessage(message + (unconfirmed
                ? "\n无法确认最后一次输入是否送达。请先在电脑核对，不要重复发送。"
                : "\n已清除旧画面和草稿，未自动重发输入。"))
            .setNegativeButton("返回会话", null);
        if ((last == DesktopBackend.State.DISCONNECTED || last == DesktopBackend.State.UNAVAILABLE)
            && canUseDesktop(desktop)) {
            dialog.setPositiveButton("读取可用会话", (ignored, button) -> {
                if (!active || !canUseDesktop(desktop)) return;
                DesktopBackend.State current = backend.state(desktop);
                if (current == DesktopBackend.State.DISCONNECTED || current == DesktopBackend.State.UNAVAILABLE)
                    backend.loadShares(desktop, identities);
            });
        }
        dialog.show();
    }

    private void leaveControl(boolean disconnect) {
        if (controlPanel == null) return;
        DesktopBackend.Desktop original = controlDesktop;
        long exact = controlHandle;
        controlPanel.closeLocally();
        controlPanel = null;
        controlDesktop = null;
        controlHandle = 0;
        if (disconnect) backend.disconnectController(original, exact);
        render();
    }

    private void refreshOrdinarySessionsOnReturn(boolean returned) {
        if (!returned || !active || !projectionForeground || !showingSessions
                || backend == null || controlPanel != null || transcriptDesktop != null) return;
        long epoch = catalogueForegroundEpoch;
        try {
            for (DesktopBackend.Desktop row : store.read()) {
                if (!canUseDesktop(row) || !canAutomaticallyReadCatalogue(row)
                        || (selected != null && !selected.equals(row.localId))) continue;
                DesktopBackend.State state = backend.state(row);
                if (state == DesktopBackend.State.DISCONNECTED && initialSessionLoads.contains(row.localId))
                    readOrdinaryAutomatically(row);
                else if (ForegroundCatalogueRefresh.shouldRefresh(returned, showingSessions, true, true,
                        state == DesktopBackend.State.CATALOGUE_READY && !backend.archiveCatalogue(row),
                        !backend.readingProjects(row))) {
                    backend.reloadForegroundCatalogue(row, identities, () -> epoch == catalogueForegroundEpoch);
                }
            }
        } catch (IOException ignored) {
            // Do not infer connection authorizations from an unreadable device list.
        }
    }

    private void observeDefaultNetwork() {
        if (networkCallback != null) return;
        android.net.ConnectivityManager manager = getSystemService(android.net.ConnectivityManager.class);
        if (manager == null) return;
        android.net.ConnectivityManager.NetworkCallback callback =
                new android.net.ConnectivityManager.NetworkCallback() {
            @Override public void onCapabilitiesChanged(android.net.Network network, android.net.NetworkCapabilities caps) {
                if (networkCallback != this) return;
                if (!caps.hasCapability(android.net.NetworkCapabilities.NET_CAPABILITY_VALIDATED)) {
                    onLost(network);
                    return;
                }
                if (network.equals(validatedNetwork)) return;
                validatedNetwork = network;
                sessionRetryHandler.removeCallbacks(retryAfterNetworkChange);
                sessionRetryHandler.postDelayed(retryAfterNetworkChange, NETWORK_SETTLE_MS);
            }

            @Override public void onLost(android.net.Network network) {
                if (networkCallback != this || !network.equals(validatedNetwork)) return;
                validatedNetwork = null;
                sessionRetryHandler.removeCallbacks(retryAfterNetworkChange);
            }
        };
        try {
            manager.registerDefaultNetworkCallback(callback, sessionRetryHandler);
            connectivityManager = manager;
            networkCallback = callback;
        } catch (RuntimeException unavailable) {
            // Older/vendor-specific behavior must not disable the existing retry path.
        }
    }

    private void stopObservingDefaultNetwork() {
        android.net.ConnectivityManager.NetworkCallback callback = networkCallback;
        networkCallback = null;
        validatedNetwork = null;
        sessionRetryHandler.removeCallbacks(retryAfterNetworkChange);
        if (callback != null && connectivityManager != null) {
            try { connectivityManager.unregisterNetworkCallback(callback); }
            catch (RuntimeException alreadyLost) { /* Existing timer remains the fallback. */ }
        }
        connectivityManager = null;
    }

    private void retryOrdinaryAfterNetworkChange() {
        if (!active || !projectionForeground || !showingSessions || backend == null
                || controlPanel != null || transcriptDesktop != null || validatedNetwork == null) return;
        try {
            if (connectivityManager == null || !validatedNetwork.equals(connectivityManager.getActiveNetwork()))
                return;
            for (DesktopBackend.Desktop row : ordinaryReadOrder()) {
                if ((selected != null && !selected.equals(row.localId))
                        || !canUseDesktop(row) || !canAutomaticallyReadCatalogue(row)
                        || !initialSessionLoads.contains(row.localId)) continue;
                DesktopBackend.State state = backend.state(row);
                if (state == DesktopBackend.State.DISCONNECTED || state == DesktopBackend.State.UNAVAILABLE) {
                    readOrdinaryAutomatically(row);
                    return;
                }
            }
        } catch (IOException | SecurityException ignored) {
            // A missing trusted device index or network hint never starts a request.
        }
    }

    @Override protected void onStart() {
        super.onStart();
        restoreInitialDevices();
        projectionForeground = true;
        observeDefaultNetwork();
        boolean returned = returnedFromStop;
        returnedFromStop = false;
        if (backend != null) {
            long epoch = ++projectForegroundEpoch;
            backend.afterProjectReset(() -> {
                if (!active || !projectionForeground || epoch != projectForegroundEpoch) return;
                backend.projectForeground(true);
                projectForegroundReady = true;
                // The worker has finished retiring the previous foreground's views.
                refreshOrdinarySessionsOnReturn(returned);
                if (showingProjects) {
                    initialProjectRead = true;
                    render();
                }
            });
        }
        loadInitialOrdinarySessions();
        sessionRetryHandler.postDelayed(retryOrdinarySessions, ORDINARY_RETRY_MS);
        schedulePreparingCatalogueRetry();
    }

    @Override protected void onStop() {
        projectionForeground = false;
        stopObservingDefaultNetwork();
        returnedFromStop = true;
        catalogueForegroundEpoch++;
        projectForegroundReady = false;
        projectForegroundEpoch++;
        closeTranscript();
        if (backend != null) backend.projectForeground(false);
        sessionRetryHandler.removeCallbacks(retryOrdinarySessions);
        sessionRetryHandler.removeCallbacks(retryPreparingCatalogues);
        preparingRetries.clear();
        if (sessionBrowser != null) {
            sessionBrowser.scrollResultGeneration++;
            sessionBrowser.flatCatalogue.clear();
        }
        if (controlPanel != null) leaveControl(true);
        if (showingProjects) {
            clearProjectPage();
            render();
        }
        stopManagementViews();
        super.onStop();
    }

    private void stopManagementViews() {
        for (TextView viewport : managementViewports.values()) viewport.setText("");
        managementViewports.clear();
        if (backend != null) backend.stopManagementViews();
    }

    @Override public void onBackPressed() {
        if (controlPanel != null) leaveControl(true);
        else if (showingSettings) {
            if (settingsReturn == SettingsReturn.PROJECTS) navigateProjects();
            else navigateHome(settingsReturn == SettingsReturn.SESSIONS);
        } else if (showingProjects) navigateHome(true);
        else if (showingSessions) navigateHome(false);
        else super.onBackPressed();
    }

    private void editDesktopAlias(DesktopBackend.Desktop desktop, String displayName) {
        EditText input = new EditText(this);
        input.setSingleLine();
        input.setSaveEnabled(false);
        input.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_CAP_SENTENCES);
        input.setHint("仅保存在这部手机");
        input.setText(displayName);
        input.selectAll();
        AlertDialog dialog = new AlertDialog.Builder(this)
            .setTitle("设备设置")
            .setMessage("别名仅保存在本机，不会更改电脑上的名称或共享授权。")
            .setView(input)
            .setNegativeButton("取消", null)
            .setPositiveButton("保存", null).create();
        dialog.setOnShowListener(unused -> dialog.getButton(AlertDialog.BUTTON_POSITIVE)
            .setOnClickListener(view -> {
                try {
                    store.renameAlias(desktop, input.getText().toString());
                    dialog.dismiss();
                    render();
                } catch (IllegalArgumentException invalid) {
                    input.setError("请输入 1–100 字符的别名，不含换行或控制字符。");
                } catch (IOException | RuntimeException failure) {
                    input.setError("未保存。请返回设备列表后再试。");
                }
            }));
        dialog.show();
        dialog.getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
    }

    private void manualPairing() {
        if (backend == null || pairingPending) return;
        LinearLayout form = new LinearLayout(this);
        form.setOrientation(LinearLayout.VERTICAL);
        EditText relay = new EditText(this);
        relay.setSingleLine();
        relay.setSaveEnabled(false);
        relay.setHint("从电脑复制中转地址");
        try {
            for (DesktopBackend.Desktop desktop : store.read())
                if (desktop.localId.equals(selected)) relay.setText(desktop.relay.toString());
        } catch (IOException ignored) {}
        relay.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        EditText code = new EditText(this);
        code.setSingleLine();
        code.setSaveEnabled(false);
        code.setHint("粘贴电脑显示的完整配对码");
        code.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
        addPairingField(form, "中转地址", relay);
        addPairingField(form, "配对码", code);
        relay.setNextFocusForwardId(code.getId());
        relay.setImeOptions(android.view.inputmethod.EditorInfo.IME_ACTION_NEXT
            | android.view.inputmethod.EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING);
        code.setImeOptions(android.view.inputmethod.EditorInfo.IME_ACTION_DONE
            | android.view.inputmethod.EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING);
        AlertDialog dialog = new AlertDialog.Builder(this).setTitle("配对桌面")
            .setView(pairingDialogContent(form)).setNegativeButton("取消", null).setPositiveButton("请求桌面批准", null).create();
        dialog.setOnDismissListener(unused -> code.getText().clear());
        dialog.getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        dialog.getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
        dialog.show();
        if (relay.length() == 0) relay.requestFocus(); else code.requestFocus();
        code.setOnEditorActionListener((view, actionId, event) -> {
            if (actionId != android.view.inputmethod.EditorInfo.IME_ACTION_DONE) return false;
            dialog.getButton(AlertDialog.BUTTON_POSITIVE).performClick();
            return true;
        });
        dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(unused -> {
            final URI locator;
            try { locator = DesktopBackend.Desktop.checkedRelay(relay.getText().toString().trim()); }
            catch (IllegalArgumentException e) { relay.requestFocus(); relay.setError("请输入有效的中转地址，可从电脑版复制"); return; }
            final PairingInvite invite;
            try { invite = PairingInvite.fromPasted(locator, code.getText()); }
            catch (IllegalArgumentException e) { code.requestFocus(); code.setError("请粘贴电脑显示的完整配对码"); return; }
            dialog.dismiss();
            redeem(invite);
        });
    }

    private void addPairingField(LinearLayout form, String caption, EditText input) {
        input.setId(android.view.View.generateViewId());
        input.setImportantForAutofill(android.view.View.IMPORTANT_FOR_AUTOFILL_NO);
        TextView label = home.title(form, caption, 15, false);
        label.setLabelFor(input.getId());
        form.addView(input, new LinearLayout.LayoutParams(-1, -2));
    }

    private ScrollView pairingDialogContent(LinearLayout content) {
        int padding = Math.round(20 * getResources().getDisplayMetrics().density);
        content.setPadding(padding, padding / 2, padding, padding / 2);
        ScrollView scroll = new ScrollView(this);
        scroll.addView(content, new ScrollView.LayoutParams(-1, -2));
        return scroll;
    }

    private void scanPairing() {
        if (backend == null || pairingPending || scanOwner != null) return;
        scanOwner = ScanMailbox.start();
        startActivityForResult(new Intent(this, ScanActivity.class)
            .putExtra(ScanActivity.SCAN_OWNER, scanOwner.toString()), 401);
    }

    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request != 401) return;
        boolean cameraDenied = result == ScanActivity.RESULT_CAMERA_DENIED;
        if (cameraDenied && (scanOwner == null || data == null
            || !scanOwner.toString().equals(data.getStringExtra(ScanActivity.SCAN_OWNER)))) return;
        PairingInvite invite = ScanMailbox.take(scanOwner);
        scanOwner = null;
        if (cameraDenied) {
            if (invite != null) invite.close();
            if (active && backend != null && !pairingPending && !isFinishing())
                new AlertDialog.Builder(this).setTitle("无法使用相机")
                    .setMessage("没有相机权限。你仍可手动输入配对码。")
                    .setPositiveButton("输入配对码", (dialog, which) -> manualPairing())
                    .setNegativeButton("取消", null).show();
            return;
        }
        if (invite == null) return;
        if (!active || backend == null || result != RESULT_OK) { invite.close(); return; }
        confirm(invite);
    }

    private void confirm(PairingInvite invite) {
        if (pendingConfirmation != null) pendingConfirmation.close();
        pendingConfirmation = invite;
        LinearLayout confirmation = new LinearLayout(this);
        confirmation.setOrientation(LinearLayout.VERTICAL);
        TextView instructions = new TextView(this);
        instructions.setText("中继：" + invite.relay.getHost() + "\n请求后，请在电脑上点同意。");
        confirmation.addView(instructions);
        Button details = new Button(this);
        details.setText("查看连接详情");
        TextView detailText = new TextView(this);
        detailText.setText("电脑指纹：" + invite.hostFingerprintPrefix + "\n中继地址：" + invite.relay);
        detailText.setVisibility(android.view.View.GONE);
        details.setOnClickListener(unused -> {
            boolean visible = detailText.getVisibility() == android.view.View.VISIBLE;
            detailText.setVisibility(visible ? android.view.View.GONE : android.view.View.VISIBLE);
            details.setText(visible ? "查看连接详情" : "收起连接详情");
        });
        confirmation.addView(details);
        confirmation.addView(detailText);
        AlertDialog dialog = new AlertDialog.Builder(this).setTitle("确认添加这台电脑")
            .setView(pairingDialogContent(confirmation))
            .setNegativeButton("取消", null)
            .setPositiveButton("请求电脑批准", (unused, button) -> redeem(invite)).create();
        dialog.setOnDismissListener(unused -> {
            invite.close();
            if (pendingConfirmation == invite) pendingConfirmation = null;
        });
        dialog.setOnCancelListener(unused -> invite.close());
        dialog.show();
        dialog.getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
    }

    private void cancelEnrollment() {
        if (!pairingPending || cancellingEnrollment) return;
        long epoch = enrollmentEpoch;
        cancellingEnrollment = true;
        render();
        backend.cancelEnrollment(removed -> runOnUiThread(() ->
            finishEnrollment(epoch, removed ? PairingNotice.CANCELLED : PairingNotice.CANCEL_UNCONFIRMED)));
    }

    private void finishEnrollment(long epoch, PairingNotice notice) {
        if (!active || epoch != enrollmentEpoch) return;
        enrollmentEpoch++;
        pairingPending = false;
        enrollmentStarted = false;
        cancellingEnrollment = false;
        pairingNotice = notice;
        render();
    }

    private void redeem(PairingInvite invite) {
        if (!active || backend == null || pairingPending) { invite.close(); return; }
        long epoch = ++enrollmentEpoch;
        pairingNotice = PairingNotice.NONE;
        pairingPending = true;
        enrollmentStarted = false;
        render();
        DesktopBackend.EnrollmentCallback completion = new DesktopBackend.EnrollmentCallback() {
            @Override public void approved(DesktopBackend.Desktop desktop) {
                runOnUiThread(() -> {
                    if (!active || epoch != enrollmentEpoch) return;
                    finishEnrollment(epoch, PairingNotice.SAVED);
                    loadInitialOrdinarySessions();
                });
            }
            @Override public void state(DesktopBackend.EnrollmentState state) {
                if (state == DesktopBackend.EnrollmentState.WAITING_FOR_DESKTOP) {
                    runOnUiThread(() -> {
                        if (!active || epoch != enrollmentEpoch || cancellingEnrollment) return;
                        enrollmentStarted = true;
                        render();
                    });
                    return;
                }
                PairingNotice notice = state == DesktopBackend.EnrollmentState.HARDWARE_UNAVAILABLE
                    ? PairingNotice.HARDWARE_UNAVAILABLE
                    : state == DesktopBackend.EnrollmentState.BIOMETRICS_NOT_ENROLLED
                        ? PairingNotice.BIOMETRICS_NOT_ENROLLED : PairingNotice.FAILED;
                runOnUiThread(() -> finishEnrollment(epoch, notice));
            }
        };
        try { backend.redeemInvite(invite, identities, completion); }
        finally { invite.close(); }
    }

    private String label(DesktopBackend.State state) {
        switch (state) {
            case WAITING_FOR_DESKTOP: return "请在电脑上点同意";
            case LOADING_SHARES: return SharedCatalogueProgress.READING.label;
            case LAUNCH_READY: return "选择项目和 CLI";
            case MANAGEMENT_READY: return "会话管理已连接";
            case MANAGEMENT_VIEWING: return "原会话已接入";
            case MANAGEMENT_WAITING: return "正在提交管理操作";
            case SHARES_READY: return "共享会话";
            case CATALOGUE_PREPARING: return SharedCatalogueProgress.PREPARING.label;
            case CATALOGUE_READY: return "会话列表（只读）";
            case AWAITING_OBSERVER: return "正在连接会话，请按手机提示确认";
            case OBSERVING: return "会话快照";
            case CONTROLLING: return "已获控制批准";
            case DISCONNECTED: return "未连接";
            case REVOKED: return "已撤销";
            default: return "暂不可用，请检查电脑连接";
        }
    }

    private TextView text(String value, int size) {
        TextView view = new TextView(this);
        view.setText(value);
        view.setTextSize(size);
        view.setPadding(0, 8, 0, 8);
        content.addView(view);
        return view;
    }

    private Button button(String title, Runnable action) {
        Button button = new Button(this);
        button.setText(title);
        button.setOnClickListener(unused -> action.run());
        content.addView(button);
        return button;
    }
}
