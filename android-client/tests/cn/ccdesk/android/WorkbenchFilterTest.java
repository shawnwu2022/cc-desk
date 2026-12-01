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
        System.out.println("Workbench catalogue filters: 15 state combinations passed");
    }
}