package cn.ccdesk.android;

public final class WorkbenchPullGestureTest {
    private static void check(boolean actual, String label) {
        if (!actual) throw new AssertionError(label);
    }

    public static void main(String[] args) {
        WorkbenchPullGesture pull = new WorkbenchPullGesture(8, 72);
        pull.start(0, 0, true);
        pull.move(1, 50, true);
        check(pull.claimed() && !pull.ready() && !pull.finish(), "short pull claims but does not refresh");

        pull.start(0, 0, true);
        pull.move(0, 72, true);
        check(pull.ready() && pull.finish() && !pull.finish(), "one refresh on release at threshold");

        pull.start(0, 0, false);
        pull.move(0, 100, true);
        check(!pull.claimed() && !pull.finish(), "scroll beginning off top cannot refresh");

        pull.start(0, 0, true);
        pull.move(30, 5, true);
        pull.move(30, 100, true);
        check(!pull.finish(), "horizontal gesture cannot turn into pull");

        pull.start(0, 0, true);
        pull.move(0, -10, true);
        pull.move(0, 85, true);
        check(!pull.finish(), "upward scroll cannot turn into pull");

        pull.start(0, 0, true);
        pull.move(0, 80, false);
        check(!pull.finish(), "inertial/list scrolling is not refresh");

        pull.start(0, 0, true);
        pull.move(0, 80, true);
        pull.move(0, 30, true);
        check(pull.claimed() && !pull.finish(), "reversing below threshold disarms refresh");

        pull.start(0, 0, true);
        pull.move(0, 80, true);
        pull.cancel();
        check(!pull.ready() && !pull.finish(), "touch cancellation or multitouch never refreshes");
        System.out.println("Workbench pull gesture checks passed");
    }
}