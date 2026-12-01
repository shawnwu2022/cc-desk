package cn.ccdesk.android;

public final class TerminalViewModeTest {
    private static void require(boolean condition, String message) {
        if (!condition) throw new AssertionError(message);
    }

    public static void main(String[] args) {
        require(TerminalViewMode.returnToTerminal(0, true, 0, false), "exact unavailable page must release the original terminal");
        require(TerminalViewMode.returnToTerminal(32, false, null, false), "lost compact eligibility must return to terminal");
        require(!TerminalViewMode.returnToTerminal(32, true, 0, false), "stale page cannot change the current mode");
        require(!TerminalViewMode.returnToTerminal(32, true, null, false), "a page still loading is not unavailable");
        require(!TerminalViewMode.returnToTerminal(32, true, 32, true), "supported empty or populated page remains compact");
        require(!TerminalViewMode.returnToTerminal(-1, false, null, false), "terminal does not need compact eligibility");
        require(TerminalViewMode.canSwitch(32, -1, false), "manual terminal return must remain available");
        require(!TerminalViewMode.canSwitch(-1, 0, false), "unavailable compact mode cannot fabricate a request");
        require(TerminalViewMode.canSwitch(-1, 0, true), "compact mode remains available to retry");
        require(!TerminalViewMode.canSwitch(-1, -1, true), "do not reselect the current mode");
    }
}
