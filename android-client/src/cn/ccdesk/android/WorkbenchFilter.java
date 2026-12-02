package cn.ccdesk.android;

/** 只使用桌面明确提供的生命周期；未知状态不假定为打开或关闭。 */
enum WorkbenchFilter {
    ALL("全部"), OPEN("已打开"), CLOSED("已关闭");

    private final String label;

    WorkbenchFilter(String label) { this.label = label; }
    String label() { return label; }

    static WorkbenchFilter fromSavedName(String name) {
        if (OPEN.name().equals(name)) return OPEN;
        if (CLOSED.name().equals(name)) return CLOSED;
        return ALL;
    }

    static String displayLabel(String lifecycle) {
        if (OPEN.includes(lifecycle)) return OPEN.label();
        if (CLOSED.includes(lifecycle)) return CLOSED.label();
        return "history".equals(lifecycle) ? "历史" : "状态未知";
    }
    boolean includes(String lifecycle) {
        return this == ALL || (this == OPEN && "open".equals(lifecycle))
            || (this == CLOSED && "closed".equals(lifecycle));
    }
}