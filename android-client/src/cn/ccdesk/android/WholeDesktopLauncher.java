package cn.ccdesk.android;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.text.InputType;
import android.widget.EditText;
import java.net.URI;
import java.util.UUID;

final class WholeDesktopLauncher {
    // Public certificate of the official 1.5.3 GitHub Android APK; verified against its published digest.
    private static final String SIGNER_SHA256 = "e92d44ba9b65003c7340683b0a9234f617c1b23a1dd90e89f7d04170b72bfc86";
    private final Activity activity;
    private final SharedPreferences settings;

    WholeDesktopLauncher(Activity activity) {
        this.activity = activity;
        settings = activity.getSharedPreferences("whole-desktop-targets", Activity.MODE_PRIVATE);
    }

    boolean configured(UUID device) {
        return target(device) != null;
    }

    void configure(UUID device, String name, Runnable changed) {
        EditText input = new EditText(activity);
        input.setSingleLine(true);
        input.setInputType(InputType.TYPE_CLASS_NUMBER);
        input.setHint("RustDesk 数字 ID");
        URI current = target(device);
        if (current != null) input.setText(current.getPath().substring("/new/".length()));
        AlertDialog dialog = new AlertDialog.Builder(activity)
            .setTitle("整机桌面 · " + name)
            .setMessage("先在电脑端设置 RustDesk 无人值守，并在两端配置同一个自建服务。这里只保存电脑的数字 ID，不保存密码。CC Desk 的配对不代表整机授权。")
            .setView(input).setPositiveButton("保存", null).setNegativeButton("取消", null)
            .setNeutralButton("移除入口", (d, which) -> {
                settings.edit().remove(device.toString()).apply();
                changed.run();
                notice("入口已移除", "如需撤销实际控制权限，请在电脑的 RustDesk 中断开现有连接并关闭无人值守；如需保留无人值守，请更换访问密码。");
            }).create();
        dialog.show();
        dialog.getButton(AlertDialog.BUTTON_NEUTRAL).setVisibility(current == null
            ? android.view.View.GONE : android.view.View.VISIBLE);
        dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v -> {
            URI value = WholeDesktopTarget.parse(input.getText().toString());
            if (value == null) { input.setError("请输入电脑 RustDesk 显示的数字 ID"); return; }
            settings.edit().putString(device.toString(), value.getPath().substring("/new/".length())).apply();
            dialog.dismiss();
            changed.run();
        });
    }

    void connect(UUID device) {
        URI value = target(device);
        if (value == null) return;
        try {
            PackageManager pm = activity.getPackageManager();
            if (!pm.hasSigningCertificate(WholeDesktopTarget.PROVIDER_PACKAGE, signerBytes(),
                    PackageManager.CERT_INPUT_SHA256)) {
                notice("未找到已验证的 RustDesk", "请从 RustDesk 官方 GitHub 安装签名 Android 版，再配置自建服务。不会把连接交给其他应用。");
                return;
            }
            activity.startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(value.toASCIIString()))
                .setPackage(WholeDesktopTarget.PROVIDER_PACKAGE));
        } catch (ActivityNotFoundException | SecurityException e) {
            notice("无法打开整机桌面", "请检查 RustDesk 安装和版本。现有 CC Desk 会话不受影响。");
        }
    }

    private URI target(UUID device) {
        return WholeDesktopTarget.parse(settings.getString(device.toString(), null));
    }

    private static byte[] signerBytes() {
        byte[] result = new byte[32];
        for (int i = 0; i < result.length; i++) {
            result[i] = (byte) Integer.parseInt(SIGNER_SHA256.substring(i * 2, i * 2 + 2), 16);
        }
        return result;
    }

    private void notice(String title, String message) {
        new AlertDialog.Builder(activity).setTitle(title).setMessage(message)
            .setPositiveButton("知道了", null).show();
    }
}
