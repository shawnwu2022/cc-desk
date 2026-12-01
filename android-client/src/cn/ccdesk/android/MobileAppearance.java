package cn.ccdesk.android;

/** 保存用户意图，不保存系统外观的当前值。 */
enum MobileAppearance {
    SYSTEM("system"), LIGHT("light"), DARK("dark");

    private final String key;
    MobileAppearance(String key) { this.key = key; }
    String preferenceKey() { return key; }

    static MobileAppearance fromPreference(String value) {
        if ("light".equals(value)) return LIGHT;
        if ("dark".equals(value)) return DARK;
        return SYSTEM;
    }

    boolean isDark(boolean systemDark) { return this == DARK || (this == SYSTEM && systemDark); }
}