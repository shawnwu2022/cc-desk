package cn.ccdesk.android;

import java.util.Arrays;
import java.util.Collections;
import java.util.List;

/** 只决定界面可见动作；真实执行仍由持有授权的后端校验。 */
enum MobileSessionActions {
    CONTINUE_WRITABLE("接回会话"), RECONNECT_READ_ONLY("接回原会话（只读）"), RENAME("改名"), CLOSE("关闭会话"),
    ARCHIVE("归档"), RESTORE("恢复"), RESUME_CLOSED("继续会话"), READ_HISTORY("查看历史"),
    ARCHIVE_WHEN_CLOSED("归档　·　关闭后可用");

    final String label;
    MobileSessionActions(String label) { this.label = label; }

    static List<MobileSessionActions> forOpenCatalogue(boolean manageable, boolean readable) {
        if (!manageable) return readable ? Collections.singletonList(READ_HISTORY) : Collections.emptyList();
        return readable ? Arrays.asList(CONTINUE_WRITABLE, READ_HISTORY, RENAME, CLOSE, ARCHIVE_WHEN_CLOSED)
            : Arrays.asList(CONTINUE_WRITABLE, RENAME, CLOSE, ARCHIVE_WHEN_CLOSED);
    }

    static List<MobileSessionActions> forClosedCatalogue(boolean manageable, boolean readable) {
        if (!manageable) return readable ? Collections.singletonList(READ_HISTORY) : Collections.emptyList();
        return readable ? Arrays.asList(RESUME_CLOSED, READ_HISTORY, RENAME, ARCHIVE)
            : Arrays.asList(RESUME_CLOSED, RENAME, ARCHIVE);
    }

    static List<MobileSessionActions> forState(boolean archived, String lifecycle) {
        return forState(archived, lifecycle, false);
    }

    static List<MobileSessionActions> forState(boolean archived, String lifecycle, boolean canControl) {
        if ("closed".equals(lifecycle)) {
            return archived ? Collections.singletonList(RESTORE) : Arrays.asList(RENAME, ARCHIVE);
        }
        if (!archived && "open".equals(lifecycle)) return Arrays.asList(canControl ? CONTINUE_WRITABLE : RECONNECT_READ_ONLY, RENAME, CLOSE);
        return Collections.emptyList();
    }
}