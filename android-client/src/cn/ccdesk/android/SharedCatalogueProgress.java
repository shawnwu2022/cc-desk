package cn.ccdesk.android;

/** Presentation only: retry transitions do not grant access or represent an empty list. */
enum SharedCatalogueProgress {
    READING("正在读取共享会话"),
    PREPARING("电脑正在准备会话列表"),
    STILL_WAITING("电脑还未提供会话列表");

    static final int FAST_RETRY_LIMIT = 6;
    final String label;

    SharedCatalogueProgress(String label) {
        this.label = label;
    }

    static boolean mayStartAutomaticRead(java.util.UUID candidate, java.util.UUID selectedProjectDesktop) {
        return !candidate.equals(selectedProjectDesktop);
    }

    static boolean mayRetryAutomatically(boolean preparing, boolean ordinaryFailure, int attempts) {
        return attempts < FAST_RETRY_LIMIT && (preparing || ordinaryFailure);
    }

    static SharedCatalogueProgress forRead(boolean preparing, int fastAttempts) {
        if (fastAttempts >= FAST_RETRY_LIMIT) return STILL_WAITING;
        return preparing || fastAttempts > 0 ? PREPARING : READING;
    }
}
