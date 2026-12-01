package cn.ccdesk.android;

import java.util.ArrayList;
import java.util.List;

public final class TerminalDraftTest {
    public static void main(String[] args) {
        List<String> sent = new ArrayList<>();
        check("", TerminalDraft.Validation.EMPTY, sent);
        check("first\nsecond", TerminalDraft.Validation.SINGLE_LINE_REQUIRED, sent);
        check("first\r\nsecond", TerminalDraft.Validation.SINGLE_LINE_REQUIRED, sent);
        check("first\u2028second", TerminalDraft.Validation.SINGLE_LINE_REQUIRED, sent);
        check("first\u2029second", TerminalDraft.Validation.SINGLE_LINE_REQUIRED, sent);
        check("with\tcontrol", TerminalDraft.Validation.SINGLE_LINE_REQUIRED, sent);
        check(repeat("a", 2049), TerminalDraft.Validation.TOO_LONG, sent);
        check(repeat("\u4e2d", 683), TerminalDraft.Validation.TOO_LONG, sent);
        check(repeat("\ud83d\ude03", 513), TerminalDraft.Validation.TOO_LONG, sent);
        check(repeat("a", 20000) + "\nlast line", TerminalDraft.Validation.SINGLE_LINE_REQUIRED, sent);
        check(repeat("a", 2048), TerminalDraft.Validation.READY, sent);
        check(repeat("\u4e2d", 682) + "ok", TerminalDraft.Validation.READY, sent);
        check(repeat("\ud83d\ude03", 512), TerminalDraft.Validation.READY, sent);
        check("  exact draft  ", TerminalDraft.Validation.READY, sent);
        if (!TerminalDraft.fitsSendBytes("a\nb") || TerminalDraft.fitsSendBytes(repeat("\u4e2d", 683)))
            throw new AssertionError("shelf paste byte cap must allow local multiline drafts and reject oversize");
        if (TerminalDraft.fitsEditorReplacement(16384, 0, 1)
            || TerminalDraft.fitsEditorReplacement(16383, 0, 2)
            || !TerminalDraft.fitsEditorReplacement(16384, 2, 2)
            || !TerminalDraft.fitsEditorReplacement(16383, 0, 1))
            throw new AssertionError("shelf paste needs room for the entire insertion");
        StringBuilder pasted = new StringBuilder("left[old]right");
        String clipboard = "multiple\nlines\r\n" + repeat("x", 20000);
        String previous = pasted.replace(4, 9, clipboard).toString();
        check(previous, TerminalDraft.Validation.SINGLE_LINE_REQUIRED, sent);
        if (!pasted.toString().equals("left" + clipboard + "right") || sent.size() != 4)
            throw new AssertionError("invalid draft was changed or dispatched");
        System.out.println("TerminalDraftTest: PASS");
    }

    private static void check(String draft, TerminalDraft.Validation expected, List<String> sent) {
        int calls = sent.size();
        if (TerminalDraft.validate(draft) != expected || TerminalDraft.dispatch(draft, sent::add) != expected)
            throw new AssertionError("wrong validation for chars=" + draft.length());
        if (expected == TerminalDraft.Validation.READY) {
            if (sent.size() != calls + 1 || !sent.get(calls).equals(draft))
                throw new AssertionError("valid text must be sent exactly once and unchanged");
        } else if (sent.size() != calls) {
            throw new AssertionError("invalid text reached actions");
        }
    }

    private static String repeat(String text, int count) {
        StringBuilder result = new StringBuilder(text.length() * count);
        for (int i = 0; i < count; i++) result.append(text);
        return result.toString();
    }
}
