package cn.ccdesk.android;

public final class MobileSessionActionsTest {
    public static void main(String[] args) throws Exception {
        Class<?> policy;
        try {
            policy = Class.forName("cn.ccdesk.android.MobileSessionActions");
        } catch (ClassNotFoundException missing) {
            throw new AssertionError("Session sheet action policy is missing", missing);
        }
        var forState = policy.getDeclaredMethod("forState", boolean.class, String.class);
        check(forState.invoke(null, false, "open"), "[RECONNECT_READ_ONLY, RENAME, CLOSE]");
        check(forState.invoke(null, false, "closed"), "[RENAME, ARCHIVE]");
        check(forState.invoke(null, true, "closed"), "[RESTORE]");
        check(forState.invoke(null, true, "open"), "[]");
        check(forState.invoke(null, false, "history"), "[]");
        check(forState.invoke(null, false, null), "[]");
        var approved = policy.getDeclaredMethod("forState", boolean.class, String.class, boolean.class);
        check(approved.invoke(null, false, "open", true), "[CONTINUE_WRITABLE, RENAME, CLOSE]");
        check(approved.invoke(null, true, "open", true), "[]");
        check(approved.invoke(null, false, "history", true), "[]");
        var closed = policy.getDeclaredMethod("forClosedCatalogue", boolean.class, boolean.class);
        check(closed.invoke(null, true, true), "[RESUME_CLOSED, READ_HISTORY, RENAME, ARCHIVE]");
        check(closed.invoke(null, false, true), "[READ_HISTORY]");
        check(closed.invoke(null, false, false), "[]");
        var open = policy.getDeclaredMethod("forOpenCatalogue", boolean.class, boolean.class);
        check(open.invoke(null, true, true), "[CONTINUE_WRITABLE, READ_HISTORY, RENAME, CLOSE, ARCHIVE_WHEN_CLOSED]");
        check(open.invoke(null, false, true), "[READ_HISTORY]");
        check(open.invoke(null, false, false), "[]");
        System.out.println("Mobile session actions: 15 permitted and fail-closed states passed");
    }
    private static void check(Object actual, String expected) {
        if (!expected.equals(actual.toString())) throw new AssertionError("Expected " + expected + " but got " + actual);
    }
}