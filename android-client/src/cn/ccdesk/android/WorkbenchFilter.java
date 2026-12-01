package cn.ccdesk.android;

/** 只使用桌面明确提供的生命周期；未知状态不假定为打开或关闭。 */
enum WorkbenchFilter {
    ALL, OPEN, CLOSED;
    boolean includes(String lifecycle) {
        return this == ALL || (this == OPEN && "open".equals(lifecycle))
            || (this == CLOSED && "closed".equals(lifecycle));
    }
}