package cn.ccdesk.android;

public final class MobileAppearanceTest {
    public static void main(String[] args) throws Exception {
        Class<?> mode;
        try {
            mode = Class.forName("cn.ccdesk.android.MobileAppearance");
        } catch (ClassNotFoundException missing) {
            throw new AssertionError("MobileAppearance mode policy is not implemented", missing);
        }
        var parse = mode.getDeclaredMethod("fromPreference", String.class);
        var dark = mode.getDeclaredMethod("isDark", boolean.class);
        var key = mode.getDeclaredMethod("preferenceKey");
        Object follow = parse.invoke(null, "system");
        for (String fallback : new String[] {null, "", "corrupt"}) {
            if (parse.invoke(null, (Object) fallback) != follow) throw new AssertionError("fallback");
        }
        for (String input : new String[] {"system", "light", "dark"}) {
            Object selected = parse.invoke(null, input);
            if (!input.equals(key.invoke(selected))) throw new AssertionError("stored value: " + input);
            for (boolean systemDark : new boolean[] {false, true}) {
                boolean expected = input.equals("dark") || (input.equals("system") && systemDark);
                if (!Boolean.valueOf(expected).equals(dark.invoke(selected, systemDark))) {
                    throw new AssertionError("incorrect palette: " + input + " / " + systemDark);
                }
            }
        }
        System.out.println("Mobile appearance: all 3 modes, system transitions and invalid preferences passed");
    }
}