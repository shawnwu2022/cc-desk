package cn.ccdesk.android;

public final class ForegroundCatalogueRefreshTest {
    public static void main(String[] args) throws Exception {
        var policy = Class.forName("cn.ccdesk.android.ForegroundCatalogueRefresh");
        var should = policy.getDeclaredMethod("shouldRefresh", boolean.class, boolean.class, boolean.class,
            boolean.class, boolean.class, boolean.class);
        for (int bits = 0; bits < 64; bits++) {
            Object[] inputs = new Object[6];
            for (int i = 0; i < inputs.length; i++) inputs[i] = (bits & (1 << i)) != 0;
            if (!Boolean.valueOf(bits == 63).equals(should.invoke(null, inputs))) {
                throw new AssertionError("Unexpected foreground refresh decision " + bits);
            }
        }
        System.out.println("Foreground catalogue refresh: ready ordinary list only, 64 gate combinations");
    }
}
