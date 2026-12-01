package cn.ccdesk.android;

import java.nio.charset.StandardCharsets;
import java.util.function.Consumer;

/** Local draft validation only; it does not edit the draft or admit a remote action. */
final class TerminalDraft {
    static final int MAX_SEND_BYTES = 2048;
    static final int MAX_EDITOR_LENGTH = 16384;

    enum Validation { EMPTY, READY, SINGLE_LINE_REQUIRED, TOO_LONG }

    private TerminalDraft() {}

    static Validation validate(CharSequence draft) {
        if (draft.length() == 0) return Validation.EMPTY;
        if (draft.codePoints().anyMatch(c -> Character.isISOControl(c) || c == 0x2028 || c == 0x2029))
            return Validation.SINGLE_LINE_REQUIRED;
        return fitsSendBytes(draft) ? Validation.READY : Validation.TOO_LONG;
    }

    static boolean fitsSendBytes(CharSequence text) {
        return text.length() <= MAX_SEND_BYTES
            && text.toString().getBytes(StandardCharsets.UTF_8).length <= MAX_SEND_BYTES;
    }

    /** Reject a shelf paste that the existing editor filter would otherwise truncate. */
    static boolean fitsEditorReplacement(int length, int replaced, int pasted) {
        return pasted <= MAX_EDITOR_LENGTH - (length - replaced);
    }

    static Validation dispatch(String draft, Consumer<String> send) {
        Validation validation = validate(draft);
        if (validation == Validation.READY) send.accept(draft);
        return validation;
    }
}
