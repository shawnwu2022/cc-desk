package cn.ccdesk.android;

/** Shortcuts start visible and can collapse to make room for output; the IME can reveal them again. */
final class TerminalKeyShelfState {
    private boolean imeVisible;
    private boolean pinned = true;
    private boolean hiddenForCurrentIme;

    void updateIme(boolean visible) {
        if (imeVisible != visible) hiddenForCurrentIme = false;
        imeVisible = visible;
    }

    void toggle() {
        if (isVisible()) {
            pinned = false;
            hiddenForCurrentIme = imeVisible;
        } else if (imeVisible) {
            hiddenForCurrentIme = false;
        } else {
            pinned = true;
        }
    }

    boolean isVisible() {
        return pinned || (imeVisible && !hiddenForCurrentIme);
    }
}
