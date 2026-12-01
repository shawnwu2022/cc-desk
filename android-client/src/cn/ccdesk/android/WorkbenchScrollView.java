package cn.ccdesk.android;

import android.content.Context;
import android.view.MotionEvent;
import android.view.ViewConfiguration;
import android.widget.ScrollView;
import java.util.function.BooleanSupplier;
import java.util.function.Consumer;

final class WorkbenchScrollView extends ScrollView {
    enum PullHint { HIDDEN, PULL, RELEASE }

    private final WorkbenchPullGesture pull;
    private BooleanSupplier canRefresh = () -> false;
    private Consumer<PullHint> feedback = state -> {};
    private PullHint currentHint = PullHint.HIDDEN;
    private Runnable refresh = () -> {};
    private boolean ownsTouch;

    WorkbenchScrollView(Context context) {
        super(context);
        int slop = ViewConfiguration.get(context).getScaledTouchSlop();
        int distance = Math.round(72 * getResources().getDisplayMetrics().density);
        pull = new WorkbenchPullGesture(slop, Math.max(distance, slop + 1));
    }

    void setPullRefresh(BooleanSupplier available, Consumer<PullHint> indicator, Runnable action) {
        canRefresh = available;
        feedback = indicator;
        refresh = action;
    }

    @Override public boolean dispatchTouchEvent(MotionEvent event) {
        int action = event.getActionMasked();
        switch (action) {
            case MotionEvent.ACTION_DOWN:
                ownsTouch = false;
                pull.start(event.getX(), event.getY(), getScrollY() == 0 && canRefresh.getAsBoolean());
                break;
            case MotionEvent.ACTION_MOVE:
            case MotionEvent.ACTION_UP:
                pull.move(event.getX(), event.getY(), getScrollY() == 0);
                break;
            case MotionEvent.ACTION_POINTER_DOWN:
            case MotionEvent.ACTION_CANCEL:
                pull.cancel();
                break;
            default:
                break;
        }
        boolean handled = super.dispatchTouchEvent(event);
        if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) {
            boolean fire = pull.finish() && ownsTouch;
            ownsTouch = false;
            showHint(PullHint.HIDDEN);
            if (fire && canRefresh.getAsBoolean()) refresh.run();
        } else if (ownsTouch) {
            showHint(pull.ready() ? PullHint.RELEASE : pull.claimed() ? PullHint.PULL : PullHint.HIDDEN);
        }
        return handled;
    }

    private void showHint(PullHint hint) {
        if (hint == currentHint) return;
        currentHint = hint;
        feedback.accept(hint);
    }

    @Override public boolean onInterceptTouchEvent(MotionEvent event) {
        if (!ownsTouch && event.getActionMasked() == MotionEvent.ACTION_MOVE && pull.claimed()) {
            // 结束原滚动跟踪；框架会给原来的子视图发送 CANCEL。
            MotionEvent cancel = MotionEvent.obtain(event);
            cancel.setAction(MotionEvent.ACTION_CANCEL);
            try { super.onInterceptTouchEvent(cancel); }
            finally { cancel.recycle(); }
            ownsTouch = true;
            return true;
        }
        return super.onInterceptTouchEvent(event);
    }

    @Override public boolean onTouchEvent(MotionEvent event) {
        if (ownsTouch) return true;
        if (event.getActionMasked() == MotionEvent.ACTION_MOVE && pull.claimed()) {
            MotionEvent cancel = MotionEvent.obtain(event);
            cancel.setAction(MotionEvent.ACTION_CANCEL);
            try { super.onTouchEvent(cancel); }
            finally { cancel.recycle(); }
            ownsTouch = true;
            return true;
        }
        return super.onTouchEvent(event);
    }
}