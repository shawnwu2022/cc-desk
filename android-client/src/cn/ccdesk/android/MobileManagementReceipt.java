package cn.ccdesk.android;

/** The stale-selection receipt is local and never represents a native action response. */
final class MobileManagementReceipt {
    static final int SELECTION_CHANGED = 4;

    private MobileManagementReceipt() {}

    static String message(int outcome) {
        switch (outcome) {
            case 0: return null;
            case 1: return "操作已完成";
            case 2: return "操作未获授权";
            case SELECTION_CHANGED: return "这条会话已变化或不可用，操作未执行。请刷新后重新点选。";
            default: return "结果尚未确认，请刷新核对，不会自动重试";
        }
    }
}
