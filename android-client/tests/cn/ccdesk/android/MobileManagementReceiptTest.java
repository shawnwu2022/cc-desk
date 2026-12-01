package cn.ccdesk.android;

public final class MobileManagementReceiptTest {
    public static void main(String[] args) throws Exception {
        var receipts = Class.forName("cn.ccdesk.android.MobileManagementReceipt");
        var status = receipts.getDeclaredMethod("message", int.class);
        int stale = receipts.getDeclaredField("SELECTION_CHANGED").getInt(null);
        if (stale < 4) throw new AssertionError("A local pre-dispatch rejection cannot overlap native receipts");
        expect(status.invoke(null, 0), null);
        expect(status.invoke(null, 1), "操作已完成");
        expect(status.invoke(null, 2), "操作未获授权");
        expect(status.invoke(null, 3), "结果尚未确认，请刷新核对，不会自动重试");
        expect(status.invoke(null, stale), "这条会话已变化或不可用，操作未执行。请刷新后重新点选。");
        expect(status.invoke(null, 99), "结果尚未确认，请刷新核对，不会自动重试");
        System.out.println("Management receipts: local selection change and native results stay distinct");
    }

    private static void expect(Object actual, String expected) {
        if (!java.util.Objects.equals(actual, expected)) throw new AssertionError("Expected " + expected + ", got " + actual);
    }
}
