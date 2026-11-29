# 从 Android 控制 Windows 整机

整机桌面独立于 CC Desk 会话共享。CC Desk 不授予 Windows 桌面权限，也不把设备配对当作远程桌面认证。手机从设备卡片打开 RustDesk 操作画面、键盘和鼠标。它需要两端安装 RustDesk；不是 CC Desk 内嵌的远程画面。

1. Windows 安装官方 RustDesk。先在双方设置同一自建 RustDesk 服务并核对服务器公钥，勿把现用 CC Desk WSS 中转地址作为 RustDesk 服务地址。
2. 在 Windows 的 RustDesk 安全设置中启用无人值守，并由操作者设置该电脑专用的强密码。在不需要的电脑上保持关闭。Windows 需要联网和保持唤醒。不要将远程桌面或管理端口直接公开到互联网。
3. 手机安装官方 GitHub 签名版 RustDesk。CC Desk 的「设备」选中对应电脑，点「配置整机桌面」，填写电脑 RustDesk 显示的数字 ID。该 ID 仅保存在这部手机，不随配对或分享传输。日常点「控制电脑（RustDesk）」；第一次在 RustDesk 内输入访问密码，只在自己信任的手机内保存。
4. 从手机的 RustDesk 会话菜单可断开本次连接。要撤销实际权限，应在 Windows 的 RustDesk 中关闭无人值守并断开所有现存会话。使用 RustDesk OSS 永久密码时，更换密码会使所有持有旧密码的设备以后无法凭旧密码重连，不是对单个手机的独立授权。移除 CC Desk 本地入口仅移除快捷方式；撤销 CC Desk 配对也不会撤销 RustDesk 授权。

CC Desk 不安装、启动或配置 Windows 后台服务，不保存桌面访问密码，不通过跳转参数下发密码、服务器配置或权限。Android 只接受数字 ID，跳转限制为已核验签名的官方包和固定远程桌面动作。

参考：[官方客户端](https://rustdesk.com/docs/en/client/) · [自建服务](https://rustdesk.com/docs/en/self-host/) · [签名 Android 下载](https://github.com/rustdesk/rustdesk/releases/latest)。测试时使用自建服务和隔离账号，不用日常数据。验证范围包括首次认证后无人值守屏幕与输入、锁屏/重启、重连、未授权拒绝、主动断开及授权撤销；不能以入口存在或编译成功代替实测。
