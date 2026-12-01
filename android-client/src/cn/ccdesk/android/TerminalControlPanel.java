package cn.ccdesk.android;

import android.content.Context;
import android.graphics.Insets;
import android.graphics.Typeface;
import android.text.InputFilter;
import android.text.InputType;
import android.text.TextUtils;
import android.view.Gravity;
import android.view.View;
import android.view.WindowInsets;
import android.view.ViewTreeObserver;
import android.widget.Button;
import android.widget.EditText;
import android.widget.HorizontalScrollView;
import android.widget.ImageButton;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import java.util.EnumSet;

/** One exact control screen. Rendering remote output cannot mutate/send the draft. */
final class TerminalControlPanel extends LinearLayout {
    enum Key { ENTER, TAB, ESCAPE, UP, DOWN, LEFT, RIGHT, CTRL_C, BACKSPACE }
    enum Result { COMMITTED, REJECTED, UNKNOWN }
    interface Completion { void finish(Result result); }
    interface Actions {
        void send(String explicitText, Completion completion);
        void key(Key key, Completion completion);
        void leave();
        default boolean chooseDialogue(int offset) { return false; }
    }

    private final Actions actions;
    private final ScrollView console;
    private final ScrollView dialogueScroll;
    private final LinearLayout dialogueBody;
    private final LinearLayout statusBar;
    private final android.widget.FrameLayout surfaces;
    private NativeDesktopBackend.DialogueSnapshot currentDialogue;
    private int dialogueOffset = -1;
    private boolean dialogueAvailable;
    private final TextView output;
    private final TextView feedback;
    private final TextView draftFeedback;
    private final EditText draft;
    private final Button send;
    private final Button jumpToLatest;
    private final ImageButton stop;
    private final TextView header;
    private final TextView mode, simple, subtitle, connection;
    private final Button paste;
    private final View modeDivider, outputDivider;
    private final TextView modeHint;
    private final LinearLayout modeOptions;
    private final LinearLayout modeBar;
    private boolean darkPalette;
    private final LinearLayout keys;
    private final HorizontalScrollView controls;
    private final Button toggleKeys;
    private final TerminalKeyShelfState keyShelf = new TerminalKeyShelfState();
    private final TerminalViewportState viewport = new TerminalViewportState();
    private ViewTreeObserver.OnPreDrawListener pendingLayout;
    private boolean applyingScroll;
    private boolean active;
    private boolean pending;
    private boolean pendingText;
    private boolean uncertain;
    private boolean closed;
    private long sequence;

    TerminalControlPanel(Context context, String source, boolean dark, EnumSet<Key> supported, Actions actions) {
        this(context, source, null, dark, supported, actions);
    }

    TerminalControlPanel(Context context, String source, String host, boolean dark, EnumSet<Key> supported, Actions actions) {
        super(context);
        this.actions = actions;
        setOrientation(VERTICAL);
        int padding = dp(12);
        setPadding(padding, padding, padding, padding);
        LinearLayout appBar = new LinearLayout(context);
        appBar.setGravity(Gravity.CENTER_VERTICAL);
        stop = new ImageButton(context);
        stop.setScaleType(android.widget.ImageView.ScaleType.CENTER);
        stop.setStateListAnimator(null);
        stop.setPadding(0, 0, 0, 0);
        stop.setContentDescription("退出并停止控制");
        stop.setOnClickListener(unused -> leave());
        appBar.addView(stop, new LayoutParams(dp(48), dp(48)));
        header = new TextView(context);
        header.setText(source);
        header.setTextSize(14);
        header.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        header.setPadding(dp(8), 0, dp(6), 0);
        header.setMaxLines(2);
        header.setEllipsize(TextUtils.TruncateAt.END);
        header.setAccessibilityHeading(true);
        LinearLayout identity = new LinearLayout(context);
        identity.setOrientation(VERTICAL);
        identity.addView(header);
        subtitle = new TextView(context);
        subtitle.setText(host == null ? "" : host);
        subtitle.setTextSize(11);
        subtitle.setSingleLine(true);
        subtitle.setEllipsize(TextUtils.TruncateAt.END);
        subtitle.setPadding(dp(8), 0, dp(6), 0);
        if (host == null || host.isEmpty()) subtitle.setVisibility(GONE);
        identity.addView(subtitle);
        appBar.addView(identity, new LayoutParams(0, LayoutParams.WRAP_CONTENT, 1));
        connection = new TextView(context);
        connection.setTextSize(11);
        connection.setText("连接中");
        connection.setSingleLine(true);
        appBar.addView(connection);
        connection.setPadding(0, 0, dp(4), 0);
        addView(appBar);

        modeDivider = new View(context);
        LayoutParams line = new LayoutParams(LayoutParams.MATCH_PARENT, dp(1));
        line.topMargin = dp(4);
        addView(modeDivider, line);
        modeBar = new LinearLayout(context);
        modeBar.setPadding(0, dp(10), 0, dp(10));
        modeBar.setGravity(Gravity.CENTER_VERTICAL);
        simple = new TextView(context);
        simple.setText("简洁");
        simple.setTextSize(11);
        simple.setPadding(dp(9), dp(5), dp(9), dp(5));
        simple.setEnabled(false);
        simple.setOnClickListener(unused -> chooseDialogue(0));
        simple.setContentDescription("简洁视图：当前会话不支持");
        modeOptions = new LinearLayout(context);
        modeOptions.setPadding(dp(3), dp(3), dp(3), dp(3));
        modeOptions.setGravity(Gravity.CENTER_VERTICAL);
        modeOptions.addView(simple);
        mode = new TextView(context);
        mode.setText("完整终端");
        mode.setTextSize(11);
        mode.setPadding(dp(8), dp(5), dp(8), dp(5));
        mode.setOnClickListener(unused -> chooseDialogue(-1));
        modeOptions.addView(mode);
        modeBar.addView(modeOptions);
        modeHint = new TextView(context);
        modeHint.setText("仅在支持时提供简洁视图");
        modeHint.setTextSize(11);
        modeHint.setPadding(dp(10), 0, 0, 0);
        modeHint.setMaxLines(2);
        modeHint.setEllipsize(TextUtils.TruncateAt.END);
        modeBar.addView(modeHint, new LayoutParams(0, LayoutParams.WRAP_CONTENT, 1));
        addView(modeBar);
        outputDivider = new View(context);
        addView(outputDivider, new LayoutParams(LayoutParams.MATCH_PARENT, dp(1)));

        console = new ScrollView(context);
        console.setFillViewport(true);
        HorizontalScrollView horizontal = new HorizontalScrollView(context);
        output = new TextView(context);
        output.setTypeface(Typeface.MONOSPACE);
        output.setTextSize(13);
        output.setTextIsSelectable(true);
        output.setSaveEnabled(false);
        horizontal.addView(output);
        console.addView(horizontal);
        surfaces = new android.widget.FrameLayout(context);
        surfaces.addView(console, new android.widget.FrameLayout.LayoutParams(-1, -1));
        dialogueScroll = new ScrollView(context);
        dialogueScroll.setSaveEnabled(false);
        dialogueScroll.setFillViewport(true);
        dialogueBody = new LinearLayout(context);
        dialogueBody.setOrientation(VERTICAL);
        dialogueBody.setSaveEnabled(false);
        dialogueBody.setPadding(dp(4), dp(12), dp(4), dp(12));
        dialogueScroll.addView(dialogueBody, new ScrollView.LayoutParams(-1, -2));
        dialogueScroll.setVisibility(GONE);
        surfaces.addView(dialogueScroll, new android.widget.FrameLayout.LayoutParams(-1, -1));
        addView(surfaces, new LayoutParams(LayoutParams.MATCH_PARENT, 0, 1));

        statusBar = new LinearLayout(context);
        statusBar.setGravity(Gravity.CENTER_VERTICAL);
        jumpToLatest = new Button(context);
        jumpToLatest.setText("最新输出");
        jumpToLatest.setOnClickListener(unused -> scheduleScroll(viewport.returnToLatest()));
        jumpToLatest.setEnabled(false);
        console.setOnScrollChangeListener((view, x, y, oldX, oldY) -> {
            if (!applyingScroll && y != oldY) viewport.scrolled(!console.canScrollVertically(1));
            updateLatestAction();
        });
        console.addOnLayoutChangeListener((view, l, t, r, b, oldL, oldT, oldR, oldB) -> {
            if (!closed && b - t != oldB - oldT) scheduleScroll(viewport.nextLayout());
        });

        feedback = new TextView(context);
        feedback.setText("正在同步桌面终端…");
        feedback.setTextSize(12);
        feedback.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        statusBar.addView(feedback, new LayoutParams(0, LayoutParams.WRAP_CONTENT, 1));
        statusBar.addView(jumpToLatest);
        addView(statusBar, indexOfChild(surfaces));

        draft = new EditText(context);
        draft.setHint("单行输入，最多 2048 字节（UTF-8）");
        draft.setTextSize(13);
        draft.setMinHeight(dp(48));
        draft.setPadding(dp(10), dp(4), dp(10), dp(4));
        draft.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_MULTI_LINE |
            InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        draft.setSaveEnabled(false);
        draft.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS);
        draft.setMaxLines(3);
        draft.setFilters(new InputFilter[] {new InputFilter.LengthFilter(TerminalDraft.MAX_EDITOR_LENGTH)});

        draftFeedback = new TextView(context);
        draftFeedback.setTextSize(12);
        draftFeedback.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        draftFeedback.setVisibility(GONE);
        send = new Button(context);
        draft.addTextChangedListener(new android.text.TextWatcher() {
            @Override public void beforeTextChanged(CharSequence text, int start, int count, int after) {}
            @Override public void onTextChanged(CharSequence text, int start, int before, int count) {
                showDraftValidation(TerminalDraft.validate(text));
                updateEnabled();
            }
            @Override public void afterTextChanged(android.text.Editable text) {}
        });
        send.setText("发送");
        send.setContentDescription("发送终端文字");
        send.setOnClickListener(unused -> {
            String captured = draft.getText().toString();
            showDraftValidation(TerminalDraft.dispatch(captured,
                text -> request(true, completion -> actions.send(text, completion))));
        });
        LinearLayout inputActions = new LinearLayout(context);
        inputActions.setGravity(Gravity.CENTER_VERTICAL);
        inputActions.addView(draft, new LayoutParams(0, LayoutParams.WRAP_CONTENT, 1));
        LayoutParams sendLayout = new LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT);
        sendLayout.leftMargin = dp(6);
        inputActions.addView(send, sendLayout);
        toggleKeys = new Button(context);
        toggleKeys.setOnClickListener(unused -> {
            keyShelf.toggle();
            layoutKeyShelf();
        });
        statusBar.addView(toggleKeys);
        LayoutParams inputLayout = new LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT);
        inputLayout.topMargin = dp(4);
        addView(inputActions, inputLayout);
        addView(draftFeedback, new LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT));

        controls = new HorizontalScrollView(context);
        controls.setFillViewport(false);
        controls.setHorizontalScrollBarEnabled(true);
        controls.setScrollbarFadingEnabled(true);
        keys = new LinearLayout(context);
        Key[] order = {Key.ESCAPE, Key.TAB, Key.CTRL_C, Key.UP, Key.DOWN,
            Key.LEFT, Key.RIGHT, Key.BACKSPACE, Key.ENTER};
        for (Key key : order) {
            if (!supported.contains(key)) continue;
            Button action = new Button(context);
            action.setText(keyLabel(key));
            action.setAllCaps(false);
            action.setContentDescription(keyDescription(key));
            action.setMinWidth(dp(48));
            action.setMinimumWidth(dp(48));
            action.setMinHeight(dp(48));
            action.setMinimumHeight(dp(48));
            action.setPadding(dp(6), 0, dp(6), 0);
            action.setOnClickListener(unused -> request(false, (completion) -> actions.key(key, completion)));
            LayoutParams keyLayout = new LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT);
            if (keys.getChildCount() != 0) keyLayout.setMarginStart(dp(4));
            keys.addView(action, keyLayout);
        }
        controls.addView(keys);
        LinearLayout keyLine = new LinearLayout(context);
        keyLine.setGravity(Gravity.CENTER_VERTICAL | Gravity.END);
        keyLine.addView(controls, new LayoutParams(0, LayoutParams.WRAP_CONTENT, 1));
        paste = new Button(context);
        paste.setText("粘贴");
        paste.setContentDescription("粘贴到输入框，不会发送");
        paste.setOnClickListener(unused -> pasteIntoDraft());
        LayoutParams pasteBox = new LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT);
        pasteBox.setMarginStart(dp(5));
        keyLine.addView(paste, pasteBox);
        addView(keyLine, indexOfChild(inputActions));
        toggleKeys.setVisibility(supported.isEmpty() ? GONE : VISIBLE);
        layoutKeyShelf();
        setOnApplyWindowInsetsListener((view, insets) -> {
            Insets safe = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
            Insets ime = insets.getInsets(WindowInsets.Type.ime());
            setPadding(padding + safe.left, padding + safe.top, padding + safe.right,
                padding + Math.max(safe.bottom, ime.bottom));
            applySystemBars();
            keyShelf.updateIme(insets.isVisible(WindowInsets.Type.ime()));
            layoutKeyShelf();
            return WindowInsets.CONSUMED;
        });
        applyAppearance(dark);
        updateEnabled();
    }

    void applyAppearance(boolean dark) {
        darkPalette = dark;
        int canvas = dark ? 0xff101823 : 0xfff8faff;
        int surface = dark ? 0xff151f2e : 0xffedf2fa;
        int ink = dark ? 0xffe6eefb : 0xff14243b;
        int subdued = dark ? 0xffaebed5 : 0xff4b607c;
        int outline = dark ? 0xff29394d : 0xffcbd7e7;
        int accent = dark ? 0xffa8caff : 0xff244d8e;
        setBackgroundColor(canvas);
        header.setTextColor(ink);
        subtitle.setTextColor(subdued);
        simple.setTextColor(subdued);
        updateConnectionBadge();
        modeDivider.setBackgroundColor(outline);
        outputDivider.setBackgroundColor(outline);
        modeOptions.setBackground(chip(canvas, outline));
        modeHint.setTextColor(subdued);
        stop.setImageDrawable(new MobileLineIcon(MobileLineIcon.Mark.BACK, dp(26), accent));
        stop.setBackground(new android.graphics.drawable.RippleDrawable(
            android.content.res.ColorStateList.valueOf(0x226880a0), null, chip(-1, -1)));
        styleDialogueMode();
        if (dialogueOffset >= 0 && currentDialogue != null) renderDialogue(currentDialogue);
        output.setTextColor(ink);
        feedback.setTextColor(subdued);
        draftFeedback.setTextColor(dark ? 0xffffb8a7 : 0xff8b2f20);
        draft.setTextColor(ink);
        draft.setHintTextColor(subdued);
        draft.setBackground(chip(surface, outline));
        for (Button button : new Button[]{jumpToLatest, toggleKeys, paste})
            styleButton(button, surface, outline, accent);
        styleButton(send, dark ? 0xff20395f : 0xffe0ebff, outline, accent);
        for (int i = 0; i < keys.getChildCount(); i++)
            styleButton((Button) keys.getChildAt(i), surface, outline, accent);
        applySystemBars();
    }

    private void applySystemBars() {
        android.view.WindowInsetsController controller = getWindowInsetsController();
        if (controller == null) return;
        int light = android.view.WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
            | android.view.WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
        controller.setSystemBarsAppearance(darkPalette ? 0 : light, light);
    }

    private android.graphics.drawable.GradientDrawable chip(int surface, int outline) {
        android.graphics.drawable.GradientDrawable background = new android.graphics.drawable.GradientDrawable();
        background.setColor(surface);
        background.setCornerRadius(dp(6));
        background.setStroke(dp(1), outline);
        return background;
    }

    private void styleButton(Button button, int surface, int outline, int accent) {
        button.setTextSize(11);
        button.setAllCaps(false);
        button.setStateListAnimator(null);
        button.setElevation(0);
        button.setTranslationZ(0);
        button.setMinHeight(dp(48));
        button.setMinimumHeight(dp(48));
        button.setMinWidth(dp(48));
        button.setMinimumWidth(dp(48));
        button.setPadding(dp(8), 0, dp(8), 0);
        button.setTextColor(new android.content.res.ColorStateList(
            new int[][] {new int[] {-android.R.attr.state_enabled}, new int[0]}, new int[] {outline, accent}));
        button.setBackground(new android.graphics.drawable.RippleDrawable(
            android.content.res.ColorStateList.valueOf(0x226880a0), chip(surface, outline), null));
    }

    private int dp(int value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }

    private void layoutKeyShelf() {
        boolean visible = !closed && keys.getChildCount() != 0 && keyShelf.isVisible();
        int visibility = visible ? VISIBLE : GONE;
        if (controls.getVisibility() != visibility) controls.setVisibility(visibility);
        String title = visible ? "收起" : "快捷键";
        toggleKeys.setContentDescription(visible ? "隐藏终端快捷键" : "显示终端快捷键");
        if (!title.contentEquals(toggleKeys.getText())) toggleKeys.setText(title);
        toggleKeys.setSelected(visible);
    }

    private static String keyDescription(Key key) {
        switch (key) {
            case LEFT: return "向左方向键";
            case RIGHT: return "向右方向键";
            case UP: return "向上方向键";
            case DOWN: return "向下方向键";
            default: return keyLabel(key);
        }
    }

    void updateDialogue(boolean eligible, NativeDesktopBackend.DialogueSnapshot page) {
        if (closed) return;
        if (dialogueAvailable != eligible) {
            dialogueAvailable = eligible;
            styleDialogueMode();
        }
        if (TerminalViewMode.returnToTerminal(dialogueOffset, eligible,
                page == null ? null : page.offset, page != null && page.page != null)
                && chooseDialogue(-1)) {
            feedback.setText("简洁视图暂不可用，正在返回原会话终端…");
            return;
        }
        if (dialogueOffset >= 0 && page != null && page.offset == dialogueOffset && page != currentDialogue) {
            currentDialogue = page;
            console.setVisibility(GONE);
            dialogueScroll.setVisibility(VISIBLE);
            statusBar.setVisibility(GONE);
            styleDialogueMode();
            renderDialogue(page);
            updateConnectionBadge();
        }
    }

    boolean showingOriginalTerminal() { return !closed && console.getVisibility() == VISIBLE; }

    private boolean chooseDialogue(int offset) {
        if (closed || pending || uncertain || !TerminalViewMode.canSwitch(dialogueOffset, offset, dialogueAvailable)
            || !actions.chooseDialogue(offset)) return false;
        dialogueOffset = offset;
        currentDialogue = null;
        dialogueBody.removeAllViews();
        if (offset < 0) {
            dialogueScroll.setVisibility(GONE);
            console.setVisibility(VISIBLE);
            statusBar.setVisibility(VISIBLE);
            feedback.setText("正在同步完整终端…");
        } else if (dialogueScroll.getVisibility() == VISIBLE) {
            renderDialogue(null);
        } else {
            feedback.setText("正在读取原会话…");
        }
        active = false;
        styleDialogueMode();
        updateConnectionBadge();
        updateEnabled();
        return true;
    }

    private void styleDialogueMode() {
        int outline = darkPalette ? 0xff29394d : 0xffcbd7e7;
        int accent = darkPalette ? 0xffa8caff : 0xff244d8e;
        int subdued = darkPalette ? 0xffaebed5 : 0xff4b607c;
        int selected = darkPalette ? 0xff243a5b : 0xffdce8fa;
        boolean compact = dialogueOffset >= 0;
        simple.setEnabled(dialogueAvailable);
        simple.setSelected(compact);
        simple.setTextColor(dialogueAvailable ? accent : subdued);
        simple.setBackground(compact ? chip(selected, outline) : null);
        simple.setContentDescription(dialogueAvailable ? "简洁视图" : "简洁视图：当前连接不支持");
        mode.setSelected(!compact);
        mode.setTextColor(compact ? subdued : accent);
        mode.setBackground(compact ? null : chip(selected, outline));
        modeHint.setText(compact ? "对话只读 · 输入和审批请用完整终端" : "仅在支持时提供简洁视图");
    }

    private void renderDialogue(NativeDesktopBackend.DialogueSnapshot snapshot) {
        if (!(getContext() instanceof android.app.Activity)) return;
        RemoteHomeView appearance = new RemoteHomeView((android.app.Activity) getContext(), darkPalette);
        dialogueBody.removeAllViews();
        if (snapshot == null) {
            appearance.body(dialogueBody, "正在读取原会话…", 14);
            return;
        }
        if (snapshot.page == null) {
            appearance.body(dialogueBody, "暂未读到结构化对话。完整终端仍可使用。", 14);
        } else {
            for (NativeDesktopBackend.HistoryMessage message : snapshot.page.messages)
                appearance.conversationMessage(dialogueBody, message.assistant, message.text, message.truncated);
            if (snapshot.page.messages.isEmpty())
                appearance.body(dialogueBody, "这页没有可显示的消息。", 14);
            if (snapshot.page.hasMore && snapshot.offset + NativeDesktopBackend.HISTORY_PAGE_SIZE <= 100_000)
                appearance.action(dialogueBody, "下一页", false,
                    () -> chooseDialogue(snapshot.offset + NativeDesktopBackend.HISTORY_PAGE_SIZE));
        }
        if (snapshot.offset > 0) appearance.action(dialogueBody, "上一页", false,
            () -> chooseDialogue(snapshot.offset - NativeDesktopBackend.HISTORY_PAGE_SIZE));
    }

    void update(String text, boolean canSend, String status) {
        if (closed) return;
        if (dialogueOffset >= 0) {
            canSend = false;
            status = "切回完整终端才能输入或审批";
        }
        if (!output.getText().toString().equals(text)) {
            output.setText(text);
            scheduleScroll(viewport.nextLayout());
        }
        if (!uncertain && !pending && (active != canSend || !canSend)
            && !status.contentEquals(feedback.getText())) feedback.setText(status);
        active = canSend && !uncertain;
        updateConnectionBadge();
        updateEnabled();
    }

    private void updateConnectionBadge() {
        connection.setText(active || currentDialogue != null ? "● 已连接" : "连接中");
        connection.setTextColor(active || currentDialogue != null ? (darkPalette ? 0xff88dfbe : 0xff176748)
            : (darkPalette ? 0xffaebed5 : 0xff4b607c));
    }

    private void showDraftValidation(TerminalDraft.Validation validation) {
        switch (validation) {
            case SINGLE_LINE_REQUIRED:
                setDraftFeedback("只能发送单行文字。草稿未修改；换行或制表请用终端按键。");
                break;
            case TOO_LONG:
                setDraftFeedback("单行输入最多 2048 字节（UTF-8），草稿未修改。");
                break;
            default:
                setDraftFeedback("");
                break;
        }
    }

    private void setDraftFeedback(String message) {
        if (!message.contentEquals(draftFeedback.getText())) draftFeedback.setText(message);
        draftFeedback.setVisibility(message.isEmpty() ? GONE : VISIBLE);
    }

    private void pasteIntoDraft() {
        if (closed || pending || uncertain) return;
        android.content.ClipboardManager manager = getContext().getSystemService(android.content.ClipboardManager.class);
        android.content.ClipData data;
        try { data = manager == null ? null : manager.getPrimaryClip(); }
        catch (SecurityException restricted) { return; }
        CharSequence content = data == null || data.getItemCount() == 0 ? null : data.getItemAt(0).getText();
        if (content == null || content.length() == 0) return;
        if (!TerminalDraft.fitsSendBytes(content)) {
            setDraftFeedback("剪贴板超过 2048 字节，未粘贴，草稿未修改。");
            return;
        }
        int start = Math.max(0, draft.getSelectionStart()), end = Math.max(0, draft.getSelectionEnd());
        int from = Math.min(start, end), to = Math.max(start, end);
        if (!TerminalDraft.fitsEditorReplacement(draft.length(), to - from, content.length())) {
            setDraftFeedback("粘贴后将超过草稿容量，未粘贴，草稿未修改。");
            return;
        }
        draft.getText().replace(from, to, content.toString());
        draft.requestFocus();
    }

    private void scheduleScroll(long exactLayout) {
        removePendingLayout();
        pendingLayout = () -> {
            removePendingLayout();
            if (viewport.follow(exactLayout) && console.getChildCount() != 0) {
                int extent = Math.max(0,
                    console.getHeight() - console.getPaddingTop() - console.getPaddingBottom());
                applyingScroll = true;
                try {
                    console.scrollTo(console.getScrollX(),
                        Math.max(0, console.getChildAt(0).getHeight() - extent));
                } finally {
                    applyingScroll = false;
                }
            }
            updateLatestAction();
            return true;
        };
        console.getViewTreeObserver().addOnPreDrawListener(pendingLayout);
        console.invalidate();
    }

    private void removePendingLayout() {
        ViewTreeObserver tree = console.getViewTreeObserver();
        if (pendingLayout != null && tree.isAlive()) tree.removeOnPreDrawListener(pendingLayout);
        pendingLayout = null;
    }

    private void updateLatestAction() {
        jumpToLatest.setEnabled(!closed && console.canScrollVertically(1));
    }

    boolean hasUnconfirmedInput() { return pending || uncertain; }

    void leave() {
        if (closed) return;
        closeLocally();
        actions.leave();
    }

    void closeLocally() {
        if (closed) return;
        closed = true;
        viewport.close();
        removePendingLayout();
        sequence++;
        active = false;
        pending = false;
        output.setText("");
        currentDialogue = null;
        dialogueBody.removeAllViews();
        jumpToLatest.setEnabled(false);
        draft.getText().clear();
        layoutKeyShelf();
        updateEnabled();
    }

    private interface Operation { void run(Completion completion); }

    private void request(boolean text, Operation operation) {
        if (!active || pending || closed) return;
        long original = ++sequence;
        pendingText = text;
        pending = true;
        feedback.setText("正在发送…");
        updateEnabled();
        operation.run(result -> {
            if (closed || original != sequence) return;
            pending = false;
            switch (result) {
                case COMMITTED:
                    if (text) draft.getText().clear();
                    feedback.setText("已发送");
                    break;
                case REJECTED:
                    feedback.setText("未发送，请检查电脑是否仍允许控制");
                    break;
                default:
                    if (text) draft.getText().clear();
                    uncertain = true;
                    active = false;
                    feedback.setText("无法确认是否送达。请先查看电脑，不要重复发送。");
                    break;
            }
            updateEnabled();
        });
    }

    private void updateEnabled() {
        boolean enabled = active && !pending && !closed;
        // 远程按键等待回执时，不中断本地输入法的候选词编辑。
        draft.setEnabled(!closed && !uncertain && !(pending && pendingText));
        send.setEnabled(enabled && draft.length() != 0);
        toggleKeys.setEnabled(!closed);
        for (int i = 0; i < keys.getChildCount(); i++) keys.getChildAt(i).setEnabled(enabled);
    }

    private static String keyLabel(Key key) {
        switch (key) {
            case ENTER: return "回车";
            case TAB: return "Tab";
            case ESCAPE: return "Esc";
            case UP: return "↑";
            case DOWN: return "↓";
            case LEFT: return "←";
            case RIGHT: return "→";
            case CTRL_C: return "Ctrl+C";
            default: return "退格";
        }
    }
}
