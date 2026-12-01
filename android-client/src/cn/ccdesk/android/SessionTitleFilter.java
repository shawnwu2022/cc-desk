package cn.ccdesk.android;

import java.util.Locale;

/** UI-only search. The caller supplies a local alias and an already-visible title, never full content. */
final class SessionTitleFilter {
    private SessionTitleFilter() {}

    static String normalize(CharSequence value) {
        if (value == null) return "";
        int start = 0;
        int end = value.length();
        while (start < end && isPadding(value.charAt(start))) start++;
        while (end > start && isPadding(value.charAt(end - 1))) end--;
        if (start == end) return "";
        return value.subSequence(start, end).toString().toLowerCase(Locale.ROOT);
    }

    private static boolean isPadding(char ch) {
        return ch <= 0x20 || Character.isSpaceChar(ch);
    }

    static boolean matches(String normalizedQuery, String alias, String visibleTitle) {
        return normalizedQuery.isEmpty() || normalize(alias).contains(normalizedQuery)
            || matchesTitle(normalizedQuery, visibleTitle);
    }

    static boolean matchesTitle(String normalizedQuery, String visibleTitle) {
        return visibleTitle != null && normalize(visibleTitle).contains(normalizedQuery);
    }
}
