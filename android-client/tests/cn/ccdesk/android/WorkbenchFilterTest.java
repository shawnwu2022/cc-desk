package cn.ccdesk.android;

public final class WorkbenchFilterTest {
    public static void main(String[] args) throws Exception {
        Class<?> rule;
        try {
            rule = Class.forName("cn.ccdesk.android.WorkbenchFilter");
        } catch (ClassNotFoundException missing) {
            throw new AssertionError("Workbench lifecycle filtering is not implemented", missing);
        }
        var values = (Object[]) rule.getDeclaredMethod("values").invoke(null);
        if (values.length != 3) throw new AssertionError("Expected All, Open, Closed");
        var restore = rule.getDeclaredMethod("fromSavedName", String.class);
        for (Object value : values) {
            if (restore.invoke(null, value.toString()) != value) throw new AssertionError("Could not restore filter");
        }
        if (restore.invoke(null, (Object) null) != values[0] || restore.invoke(null, "INVALID") != values[0])
            throw new AssertionError("Missing or invalid saved filter should show all");
        var allows = rule.getDeclaredMethod("includes", String.class);
        String[] states = {"open","closed","history","unknown",null};
        boolean[][] expected = {{true,true,true,true,true},{true,false,false,false,false},{false,true,false,false,false}};
        for (int i=0;i<values.length;i++) {
            for (int j=0;j<states.length;j++) {
                if (!Boolean.valueOf(expected[i][j]).equals(allows.invoke(values[i], (Object) states[j]))) {
                    throw new AssertionError(values[i] + " unexpectedly included or excluded " + states[j]);
                }
            }
        }
        var label = rule.getDeclaredMethod("label");
        var displayLabel = rule.getDeclaredMethod("displayLabel", String.class);
        String[] filters = {"全部", "已打开", "已关闭"};
        String[] badges = {"已打开", "已关闭", "历史", "状态未知", "状态未知"};
        for (int i=0;i<filters.length;i++) {
            if (!filters[i].equals(label.invoke(values[i]))) throw new AssertionError("Incorrect filter label");
        }
        for (int i=0;i<badges.length;i++) {
            if (!badges[i].equals(displayLabel.invoke(null, (Object) states[i]))) {
                throw new AssertionError("Incorrect status label for " + states[i]);
            }
        }
        System.out.println("Workbench catalogue filters and lifecycle labels passed");
    }
}