package cn.ccdesk.android;

/** One read-only refresh on return to an already loaded ordinary sessions page. */
final class ForegroundCatalogueRefresh {
    private ForegroundCatalogueRefresh() {}

    static boolean shouldRefresh(boolean returnedFromBackground, boolean viewingSessions,
            boolean verified, boolean inScope, boolean ordinaryListReady, boolean readLaneIdle) {
        return returnedFromBackground && viewingSessions && verified && inScope
            && ordinaryListReady && readLaneIdle;
    }
}
