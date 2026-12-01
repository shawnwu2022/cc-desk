package cn.ccdesk.android;

final class TerminalViewMode {
    private TerminalViewMode() {}

    static boolean canSwitch(int selected, int target, boolean eligible) {
        return selected != target && (target == -1 || (target >= 0 && eligible));
    }

    static boolean returnToTerminal(int selected, boolean eligible, Integer received, boolean hasPage) {
        return selected >= 0 && (!eligible || (received != null && received == selected && !hasPage));
    }
}
