package cn.ccdesk.android;

import android.app.Activity;
import android.content.res.ColorStateList;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.view.Gravity;
import android.view.WindowInsets;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

/** Android home styling and layout only. No pairing, sharing or permission decisions live here. */
final class RemoteHomeView {
    private final Activity activity;
    final LinearLayout root;
    final LinearLayout body;
    final WorkbenchScrollView scroll;
    private FrameLayout workbenchScrollContainer;
    private LinearLayout bottomNavigation;
    private boolean sessionScreen;
    private final int canvas, surface, ink, subdued, outline, accent, onAccent, activeFill, running;
    private final boolean dark;

    RemoteHomeView(Activity activity, boolean dark) {
        this.activity = activity;
        this.dark = dark;
        running = dark ? 0xff88dfbe : 0xff176748;
        canvas = dark ? 0xff101823 : 0xfff8faff;
        surface = dark ? 0xff151f2e : 0xffedf2fa;
        ink = dark ? 0xffe6eefb : 0xff14243b;
        subdued = dark ? 0xffaebed5 : 0xff4b607c;
        outline = dark ? 0xff29394d : 0xffcbd7e7;
        accent = dark ? 0xffa8caff : 0xff244d8e;
        onAccent = dark ? 0xff0f1d31 : 0xffffffff;
        activeFill = dark ? 0xff223b63 : 0xffdce8fa;
        root = column();
        root.setBackgroundColor(canvas);
        root.setOnApplyWindowInsetsListener((view, insets) -> {
            android.graphics.Insets safe = insets.getInsets(
                WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
            boolean typing = sessionScreen && insets.isVisible(WindowInsets.Type.ime());
            int bottom = typing ? Math.max(safe.bottom, insets.getInsets(WindowInsets.Type.ime()).bottom) : safe.bottom;
            view.setPadding(safe.left, safe.top, safe.right, bottom);
            if (bottomNavigation != null) {
                int visibility = typing ? android.view.View.GONE : android.view.View.VISIBLE;
                if (bottomNavigation.getVisibility() != visibility) bottomNavigation.setVisibility(visibility);
            }
            if (view.getWindowInsetsController() != null) {
                int light = android.view.WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                    | android.view.WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
                view.getWindowInsetsController().setSystemBarsAppearance(dark ? 0 : light, light);
            }
            return WindowInsets.CONSUMED;
        });
        scroll = new WorkbenchScrollView(activity);
        scroll.setFillViewport(true);
        body = column();
        body.setPadding(dp(20), dp(12), dp(20), dp(28));
        scroll.addView(body);
    }

    void build(boolean sessions, boolean settings, boolean projects, Runnable devices,
            Runnable openSessions, Runnable openSettings, Runnable openProjects) {
        LinearLayout header = column();
        header.setPadding(dp(20), dp(12), dp(20), dp(6));
        if (!sessions) root.addView(header);
        else body.setPadding(dp(12), 0, dp(12), dp(12));
        TextView title = title(header, "CC Desk", 23, true);
        title.setPadding(0, 0, 0, dp(5));
        if (sessions) {
            workbenchScrollContainer = new FrameLayout(activity);
            workbenchScrollContainer.addView(scroll, new FrameLayout.LayoutParams(-1, -1));
            root.addView(workbenchScrollContainer, new LinearLayout.LayoutParams(-1, 0, 1));
        } else {
            root.addView(scroll, new LinearLayout.LayoutParams(-1, 0, 1));
        }
        sessionScreen = sessions;
        bottomNavigation = column();
        bottomNavigation.setBackgroundColor(surface);
        bottomNavigation.setPadding(dp(8), 0, dp(8), dp(4));
        rule(bottomNavigation);
        LinearLayout nav = new LinearLayout(activity);
        bottomNavigation.addView(nav);
        tab(nav, "工作台", MobileLineIcon.Mark.WORKBENCH, sessions, openSessions);
        tab(nav, "项目", MobileLineIcon.Mark.PROJECT, projects, openProjects);
        tab(nav, "设备", MobileLineIcon.Mark.DEVICE, !sessions && !settings && !projects, devices);
        tab(nav, "设置", MobileLineIcon.Mark.SETTINGS, settings, openSettings);
        root.addView(bottomNavigation);
    }

    void enableWorkbenchPullRefresh(java.util.function.BooleanSupplier available, Runnable refresh) {
        TextView hint = new TextView(activity);
        hint.setTextSize(13);
        hint.setTextColor(ink);
        hint.setPadding(dp(14), dp(6), dp(14), dp(6));
        hint.setBackground(ripple(activeFill, 16, 0));
        hint.setImportantForAccessibility(android.view.View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        hint.setVisibility(android.view.View.GONE);
        FrameLayout.LayoutParams position = new FrameLayout.LayoutParams(-2, -2, Gravity.TOP | Gravity.CENTER_HORIZONTAL);
        position.topMargin = dp(6);
        workbenchScrollContainer.addView(hint, position);
        scroll.setPullRefresh(available, state -> {
            if (state != WorkbenchScrollView.PullHint.HIDDEN)
                hint.setText(state == WorkbenchScrollView.PullHint.RELEASE ? "松手刷新" : "下拉刷新");
            hint.setVisibility(state == WorkbenchScrollView.PullHint.HIDDEN
                ? android.view.View.GONE : android.view.View.VISIBLE);
        }, refresh);
    }

    private void tab(LinearLayout nav, String label, MobileLineIcon.Mark mark, boolean active, Runnable go) {
        Button tab = makeButton(label, false, unused -> go.run());
        tab.setSelected(active);
        tab.setBackground(ripple(surface, 0, 0));
        int color = active ? accent : subdued;
        tab.setTextColor(color);
        tab.setTextSize(11);
        tab.setMinHeight(dp(54));
        tab.setMinimumHeight(dp(54));
        tab.setCompoundDrawablePadding(dp(3));
        tab.setCompoundDrawablesWithIntrinsicBounds(null, new MobileLineIcon(mark, dp(18), color), null, null);
        tab.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        nav.addView(tab, new LinearLayout.LayoutParams(0, -2, 1));
    }

    LinearLayout compactToolbar(LinearLayout parent) {
        LinearLayout toolbar = new LinearLayout(activity);
        toolbar.setGravity(Gravity.CENTER_VERTICAL);
        parent.addView(toolbar, new LinearLayout.LayoutParams(-1, -2));
        return toolbar;
    }

    Button compactAction(LinearLayout toolbar, String text, boolean flex, Runnable action) {
        Button button = makeButton(text, false, ignored -> action.run());
        button.setTextSize(flex ? 14 : 12);
        button.setSingleLine(true);
        button.setEllipsize(android.text.TextUtils.TruncateAt.END);
        button.setGravity(flex ? Gravity.CENTER_VERTICAL | Gravity.START : Gravity.CENTER);
        if (!flex) button.setMinimumWidth(dp(48));
        selectCompactAction(button, false);
        toolbar.addView(button, new LinearLayout.LayoutParams(flex ? 0 : -2, -2, flex ? 1 : 0));
        return button;
    }

    void workbenchNew(Button button) {
        button.setTextSize(26);
        button.setTextColor(accent);
        button.setBackground(ripple(activeFill, 9, 0));
        button.setContentDescription("新建会话");
    }

    void workbenchScope(Button scope) {
        scope.setTextSize(16);
        scope.setTextColor(ink);
        scope.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        scope.setCompoundDrawablePadding(dp(8));
        scope.setCompoundDrawablesRelativeWithIntrinsicBounds(
            new MobileLineIcon(MobileLineIcon.Mark.DEVICE, dp(20), accent), null, null, null);
    }

    LinearLayout workbenchToolbar(LinearLayout parent, boolean primary) {
        LinearLayout row = compactToolbar(parent);
        row.setPadding(0, dp(primary ? 6 : 4), 0, dp(primary ? 6 : 4));
        return row;
    }

    TextView workbenchSection(LinearLayout parent, String label) {
        TextView title = line(parent, label, 13, subdued);
        title.setGravity(Gravity.CENTER_VERTICAL | Gravity.START);
        title.setPadding(dp(10), dp(4), dp(10), dp(4));
        title.setMinimumHeight(dp(37));
        title.setBackgroundColor(surface);
        title.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        title.setAccessibilityHeading(true);
        return title;
    }

    void compactIcon(Button button, MobileLineIcon.Mark mark, String accessibleName) {
        button.setText("");
        button.setContentDescription(accessibleName);
        button.setPadding(dp(15), 0, dp(15), 0);
        button.setCompoundDrawablesWithIntrinsicBounds(new MobileLineIcon(mark, dp(18), accent), null, null, null);
    }

    void selectCompactAction(Button button, boolean selected) {
        button.setSelected(selected);
        button.setBackground(ripple(selected ? activeFill : canvas, 6, 0));
        button.setTextColor(selected ? accent : subdued);
    }

    void workbenchFilter(Button button, boolean selected) {
        selectCompactAction(button, selected);
        if (selected) {
            // Target height remains 48dp; only the visual capsule is shorter.
            button.setBackground(new android.graphics.drawable.InsetDrawable(
                ripple(activeFill, 6, 0), 0, dp(7), 0, dp(7)));
        }
    }

    void compactHeading(LinearLayout header, String value) {
        TextView title = new TextView(activity);
        title.setText(value);
        title.setTextColor(ink);
        title.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        title.setTextSize(13);
        title.setAccessibilityHeading(true);
        title.setSingleLine(true);
        title.setEllipsize(android.text.TextUtils.TruncateAt.END);
        header.addView(title, new LinearLayout.LayoutParams(0, -2, 1));
    }

    android.view.View rule(LinearLayout parent) {
        android.view.View view = new android.view.View(activity);
        view.setBackgroundColor(outline);
        view.setImportantForAccessibility(android.view.View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        parent.addView(view, new LinearLayout.LayoutParams(-1, dp(1)));
        return view;
    }

    void projectRow(LinearLayout parent, String alias, java.util.List<String> providers) {
        LinearLayout row = compactToolbar(parent);
        row.setMinimumHeight(dp(54));
        compactHeading(row, alias);
        java.util.List<String> names = new java.util.ArrayList<>();
        for (String provider : providers) {
            if ("claude".equals(provider)) names.add("Claude");
            else if ("codex".equals(provider)) names.add("Codex");
            else if ("opencode".equals(provider)) names.add("OpenCode");
        }
        TextView badge = new TextView(activity);
        badge.setText(android.text.TextUtils.join(" · ", names));
        badge.setTextColor(subdued);
        badge.setTextSize(11);
        badge.setPadding(dp(8), 0, 0, 0);
        row.addView(badge);
        rule(parent);
    }

    void compactSession(LinearLayout parent, String title, String state, boolean open, Runnable openActions) {
        compactSession(parent, title, null, state, open, openActions);
    }

    void compactSession(LinearLayout parent, String title, String host, String state, boolean open,
            Runnable openActions) {
        compactSession(parent, title, host, null, state, open, openActions);
    }

    static String providerName(String provider) {
        if ("claude".equals(provider)) return "Claude";
        if ("codex".equals(provider)) return "Codex";
        if ("opencode".equals(provider)) return "OpenCode";
        return "";
    }

    void compactSession(LinearLayout parent, String title, String location, String provider,
            String state, boolean open, Runnable openActions) {
        compactSession(parent, title, location, provider, state, open, null, openActions);
    }

    void compactSession(LinearLayout parent, String title, String location, String provider,
            String state, boolean open, Runnable openHistory, Runnable openActions) {
        LinearLayout row = new LinearLayout(activity);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setMinimumHeight(dp(67));
        row.setPadding(dp(2), dp(4), dp(2), dp(4));
        android.view.View icon;
        if (providerName(provider).isEmpty()) {
            android.widget.ImageView mark = new android.widget.ImageView(activity);
            mark.setImageDrawable(new MobileLineIcon(MobileLineIcon.Mark.SESSION, dp(18), accent));
            mark.setScaleType(android.widget.ImageView.ScaleType.CENTER);
            mark.setBackground(shape(activeFill, 6, 0));
            icon = mark;
        } else {
            boolean claude = "claude".equals(provider);
            boolean openCode = "opencode".equals(provider);
            TextView letters = new TextView(activity);
            letters.setText(claude ? "Cl" : openCode ? "Oc" : "Cx");
            letters.setTextSize(12);
            letters.setGravity(Gravity.CENTER);
            letters.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
            letters.setTextColor(claude ? (dark ? 0xffffc4a5 : 0xff864529)
                : openCode ? (dark ? 0xffdccaff : 0xff584094) : accent);
            letters.setBackground(shape(claude ? (dark ? 0xff442c28 : 0xfff6e4da)
                : openCode ? (dark ? 0xff32294d : 0xffebe4f9) : activeFill, 7, 0));
            icon = letters;
        }
        icon.setImportantForAccessibility(android.view.View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        LinearLayout.LayoutParams iconLayout = new LinearLayout.LayoutParams(dp(31), dp(31));
        iconLayout.rightMargin = dp(9);
        row.addView(icon, iconLayout);
        LinearLayout labels = column();
        TextView name = new TextView(activity);
        name.setText(title);
        name.setTextColor(ink);
        name.setTextSize(14);
        name.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        name.setMaxLines(2);
        name.setEllipsize(android.text.TextUtils.TruncateAt.END);
        labels.addView(name);
        if (location != null && !location.isEmpty()) {
            TextView detail = new TextView(activity);
            detail.setText(location);
            detail.setTextSize(11);
            detail.setTextColor(subdued);
            detail.setSingleLine(true);
            detail.setEllipsize(android.text.TextUtils.TruncateAt.END);
            labels.addView(detail);
        }
        if (openHistory != null) {
            labels.setOnClickListener(view -> openHistory.run());
            labels.setFocusable(true);
            labels.setScreenReaderFocusable(true);
            labels.setContentDescription("查看会话历史：" + title + (location == null || location.isEmpty() ? "" : "，" + location));
        }
        row.addView(labels, new LinearLayout.LayoutParams(0, -2, 1));
        TextView badge = new TextView(activity);
        badge.setText("● " + state);
        badge.setTextColor(open ? running : subdued);
        badge.setTextSize(11);
        badge.setPadding(dp(8), 0, 0, 0);
        row.addView(badge, new LinearLayout.LayoutParams(-2, -2));
        if (openActions != null) {
            Button more = compactAction(row, "⋯", false, openActions);
            more.setContentDescription("会话操作：" + title);
        }
        parent.addView(row, new LinearLayout.LayoutParams(-1, -2));
        rule(parent);
    }

    void sessionSheet(String name, String target, java.util.List<MobileSessionActions> actions,
            java.util.function.Consumer<MobileSessionActions> selected) {
        android.app.Dialog dialog = new android.app.Dialog(activity);
        dialog.requestWindowFeature(android.view.Window.FEATURE_NO_TITLE);
        LinearLayout panel = sessionSheetContent(name, target, actions, option -> {
            dialog.dismiss();
            selected.accept(option);
        });
        ScrollView sheetScroll = new ScrollView(activity);
        sheetScroll.addView(panel);
        dialog.setContentView(sheetScroll);
        dialog.setCanceledOnTouchOutside(true);
        android.view.Window window = dialog.getWindow();
        if (window == null) return;
        window.addFlags(android.view.WindowManager.LayoutParams.FLAG_SECURE
            | android.view.WindowManager.LayoutParams.FLAG_DIM_BEHIND);
        window.setDimAmount(0.60f);
        window.setBackgroundDrawableResource(android.R.color.transparent);
        window.setGravity(Gravity.BOTTOM);
        dialog.show();
        window.setLayout(android.view.ViewGroup.LayoutParams.MATCH_PARENT, android.view.ViewGroup.LayoutParams.WRAP_CONTENT);
    }

    LinearLayout sessionSheetContent(String name, String target,
            java.util.List<MobileSessionActions> actions,
            java.util.function.Consumer<MobileSessionActions> selected) {
        LinearLayout panel = column();
        int radius = dp(20);
        GradientDrawable background = shape(surface, 0, outline);
        background.setCornerRadii(new float[]{radius, radius, radius, radius, 0, 0, 0, 0});
        panel.setBackground(background);
        panel.setPadding(dp(16), dp(12), dp(16), dp(12));
        android.view.View handle = new android.view.View(activity);
        handle.setBackground(shape(subdued, 3, 0));
        handle.setImportantForAccessibility(android.view.View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        LinearLayout.LayoutParams drag = new LinearLayout.LayoutParams(dp(34), dp(4));
        drag.gravity = Gravity.CENTER_HORIZONTAL;
        drag.bottomMargin = dp(8);
        panel.addView(handle, drag);
        title(panel, name, 16, true);
        body(panel, target, 12);
        for (MobileSessionActions option : actions) {
            rule(panel);
            boolean disabled = option == MobileSessionActions.ARCHIVE_WHEN_CLOSED;
            String label = disabled ? "归档" : option.label;
            String hint = disabled ? "关闭后可用"
                : option == MobileSessionActions.CONTINUE_WRITABLE ? "继续输入" : "";
            LinearLayout row = new LinearLayout(activity);
            row.setGravity(Gravity.CENTER_VERTICAL);
            row.setMinimumHeight(dp(48));
            row.setPadding(dp(2), 0, dp(5), 0);
            row.setBackground(ripple(surface, 6, 0));
            row.setOnClickListener(disabled ? null : view -> selected.accept(option));
            row.setEnabled(!disabled);
            row.setFocusable(!disabled);
            row.setContentDescription(hint.isEmpty() ? label : label + "，" + hint);
            row.setAccessibilityDelegate(new android.view.View.AccessibilityDelegate() {
                @Override public void onInitializeAccessibilityNodeInfo(
                        android.view.View host, android.view.accessibility.AccessibilityNodeInfo node) {
                    super.onInitializeAccessibilityNodeInfo(host, node);
                    node.setClassName(Button.class.getName());
                }
            });
            TextView left = new TextView(activity);
            left.setText(label);
            left.setTextColor(disabled ? subdued : ink);
            left.setTextSize(14);
            left.setCompoundDrawablePadding(dp(11));
            left.setCompoundDrawablesRelativeWithIntrinsicBounds(
                new MobileLineIcon(sheetIcon(option), dp(20), disabled ? subdued : accent), null, null, null);
            left.setImportantForAccessibility(android.view.View.IMPORTANT_FOR_ACCESSIBILITY_NO);
            row.addView(left, new LinearLayout.LayoutParams(0, -2, 1));
            if (!hint.isEmpty()) {
                TextView right = new TextView(activity);
                right.setText(hint);
                right.setTextSize(11);
                right.setTextColor(subdued);
                right.setImportantForAccessibility(android.view.View.IMPORTANT_FOR_ACCESSIBILITY_NO);
                row.addView(right, new LinearLayout.LayoutParams(-2, -2));
            }
            panel.addView(row, new LinearLayout.LayoutParams(-1, -2));
        }
        return panel;
    }

    private MobileLineIcon.Mark sheetIcon(MobileSessionActions option) {
        switch (option) {
            case CONTINUE_WRITABLE:
            case RESUME_CLOSED:
            case RECONNECT_READ_ONLY: return MobileLineIcon.Mark.PLAY;
            case READ_HISTORY: return MobileLineIcon.Mark.HISTORY;
            case RENAME: return MobileLineIcon.Mark.EDIT;
            case CLOSE: return MobileLineIcon.Mark.CLOSE;
            case ARCHIVE_WHEN_CLOSED:
            case ARCHIVE: return MobileLineIcon.Mark.ARCHIVE;
            case RESTORE: return MobileLineIcon.Mark.RESTORE;
            default: throw new AssertionError(option);
        }
    }

    LinearLayout card(LinearLayout target) {
        LinearLayout card = column();
        card.setBackground(shape(surface, 16, outline));
        card.setPadding(dp(16), dp(12), dp(16), dp(14));
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
        lp.bottomMargin = dp(12);
        target.addView(card, lp);
        return card;
    }

    TextView title(LinearLayout target, String value, int size, boolean heading) {
        TextView view = line(target, value, size, ink);
        view.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        view.setAccessibilityHeading(heading);
        return view;
    }

    TextView body(LinearLayout target, String text, int size) { return line(target, text, size, subdued); }

    void conversationMessage(LinearLayout target, boolean assistant, String text, boolean truncated) {
        LinearLayout message = column();
        LinearLayout.LayoutParams block = new LinearLayout.LayoutParams(-1, -2);
        block.bottomMargin = dp(assistant ? 16 : 13);
        if (!assistant) {
            message.setBackground(shape(dark ? 0xff19283e : 0xffe9f1ff, 8, 0));
            message.setPadding(dp(12), dp(8), dp(12), dp(8));
        }
        target.addView(message, block);
        TextView author = title(message, assistant ? "助手" : "你", 13, true);
        author.setTextColor(assistant ? subdued : accent);
        TextView content = line(message, text, 15, ink);
        content.setAutoLinkMask(0);
        content.setLinksClickable(false);
        content.setLineSpacing(dp(3), 1f);
        if (truncated) body(message, "长消息已截断", 12);
    }

    TextView status(LinearLayout target, String text, boolean engaged) {
        TextView view = new TextView(activity);
        view.setText(text);
        view.setTextSize(13);
        view.setTextColor(engaged ? accent : subdued);
        view.setPadding(dp(10), dp(3), dp(10), dp(3));
        view.setBackground(shape(engaged ? activeFill : canvas, 8, 0));
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-2, -2);
        lp.topMargin = dp(3);
        lp.bottomMargin = dp(6);
        target.addView(view, lp);
        return view;
    }

    Button action(LinearLayout target, String label, boolean primary, Runnable go) {
        return action(target, label, primary, unused -> go.run());
    }

    Button action(LinearLayout target, String label, boolean primary, android.view.View.OnClickListener listener) {
        Button button = makeButton(label, primary, listener);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
        lp.topMargin = dp(6);
        target.addView(button, lp);
        return button;
    }

    private Button makeButton(String label, boolean primary, android.view.View.OnClickListener listener) {
        Button button = new Button(activity);
        // Native state animations add elevated rounded cards around flat
        // toolbar, row and sheet actions, unlike the approved workbench.
        button.setStateListAnimator(null);
        button.setElevation(0);
        button.setTranslationZ(0);
        button.setText(label);
        button.setTextSize(15);
        button.setAllCaps(false);
        button.setGravity(Gravity.CENTER);
        button.setMinWidth(0);
        button.setMinimumWidth(0);
        button.setMinHeight(dp(48));
        button.setMinimumHeight(dp(48));
        button.setPadding(dp(10), dp(6), dp(10), dp(6));
        button.setTextColor(new ColorStateList(
            new int[][] { new int[] {-android.R.attr.state_enabled}, new int[0] },
            new int[] {subdued, primary ? onAccent : accent}));
        android.graphics.drawable.StateListDrawable backgrounds = new android.graphics.drawable.StateListDrawable();
        backgrounds.addState(new int[] {-android.R.attr.state_enabled}, shape(canvas, 12, outline));
        backgrounds.addState(new int[0], ripple(primary ? accent : canvas, 12, primary ? 0 : outline));
        button.setBackground(backgrounds);
        button.setOnClickListener(listener);
        return button;
    }

    private TextView line(LinearLayout target, String text, int size, int color) {
        TextView view = new TextView(activity);
        view.setText(text);
        view.setTextSize(size);
        view.setTextColor(color);
        view.setPadding(0, dp(3), 0, dp(4));
        target.addView(view);
        return view;
    }

    private LinearLayout column() {
        LinearLayout view = new LinearLayout(activity);
        view.setOrientation(LinearLayout.VERTICAL);
        return view;
    }

    private GradientDrawable shape(int color, int radius, int stroke) {
        GradientDrawable drawable = new GradientDrawable();
        drawable.setColor(color);
        drawable.setCornerRadius(dp(radius));
        if (stroke != 0) drawable.setStroke(dp(1), stroke);
        return drawable;
    }

    private RippleDrawable ripple(int color, int radius, int stroke) {
        return new RippleDrawable(ColorStateList.valueOf(0x226880a0), shape(color, radius, stroke), null);
    }

    private int dp(int value) { return Math.round(value * activity.getResources().getDisplayMetrics().density); }
}
