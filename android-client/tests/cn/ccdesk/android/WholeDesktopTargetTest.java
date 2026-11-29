package cn.ccdesk.android;

import java.net.URI;

public final class WholeDesktopTargetTest {
    public static void main(String[] args) {
        URI uri = WholeDesktopTarget.parse("123 456 789");
        require(uri != null && uri.toASCIIString().equals("rustdesk://connection/new/123456789"));
        require(uri.getRawQuery() == null && uri.getRawFragment() == null);
        require(WholeDesktopTarget.parse(" 123456789 ") != null);
        for (String value : new String[] { null, "", "000000", "1", "123456789012345678901",
                "123456?password=secret", "123456@other", "123456/../config",
                "rustdesk://config/abc", "１２３４５６", "123456\n789" }) {
            require(WholeDesktopTarget.parse(value) == null);
        }
        System.out.println("Whole desktop target checks passed");
    }

    private static void require(boolean condition) {
        if (!condition) throw new AssertionError("Invalid whole desktop target handling");
    }
}
