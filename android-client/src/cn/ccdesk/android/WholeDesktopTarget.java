package cn.ccdesk.android;

import java.net.URI;
import java.util.regex.Pattern;

final class WholeDesktopTarget {
    static final String PROVIDER_PACKAGE = "com.carriez.flutter_hbb";
    private static final Pattern DEVICE_ID = Pattern.compile("[1-9][0-9]{5,19}");

    private WholeDesktopTarget() {}

    static URI parse(String input) {
        if (input == null || input.length() > 32) return null;
        String id = input.replace(" ", "");
        if (!DEVICE_ID.matcher(id).matches()) return null;
        return URI.create("rustdesk://connection/new/" + id);
    }
}
