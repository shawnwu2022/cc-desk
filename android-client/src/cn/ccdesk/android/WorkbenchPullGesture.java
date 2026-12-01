package cn.ccdesk.android;

final class WorkbenchPullGesture {
    private final int slop, threshold;
    private float startX, startY;
    private boolean tracking, claimed, ready;

    WorkbenchPullGesture(int slop, int threshold) {
        this.slop = slop;
        this.threshold = threshold;
    }

    void start(float x, float y, boolean atTop) {
        cancel();
        startX = x;
        startY = y;
        tracking = atTop;
    }

    void move(float x, float y, boolean atTop) {
        if (!tracking) return;
        if (!atTop) {
            cancel();
            return;
        }
        float dx = Math.abs(x - startX);
        float dy = y - startY;
        if (!claimed && (dx > slop || Math.abs(dy) > slop)) {
            if (dy <= slop || dx >= dy) {
                cancel();
                return;
            }
            claimed = true;
        }
        ready = claimed && dy >= threshold;
    }

    boolean claimed() { return claimed; }

    boolean ready() { return ready; }

    boolean finish() {
        boolean refresh = ready;
        cancel();
        return refresh;
    }

    void cancel() { tracking = claimed = ready = false; }
}