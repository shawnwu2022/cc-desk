<script setup lang="ts">
import { useI18n } from 'vue-i18n'

const { t } = useI18n({
  useScope: 'local',
  messages: {
    zh: {
      title: '整机桌面（RustDesk）',
      summary: '从手机操作 Windows 桌面；与 CC Desk 的会话共享独立。',
      host: '在要控制的 Windows 电脑安装官方 RustDesk，将两端连接到同一个自建服务器。在 Windows 的 RustDesk 安全设置中启用无人值守并设置访问密码。CC Desk 不读取密码。',
      phone: '手机从「设备 → 配置整机桌面」填写电脑 RustDesk 的数字 ID。首次在 RustDesk 中认证后，可由 RustDesk 在信任的手机上保存凭据。',
      revoke: '离开手机时可在 RustDesk 断开。永久撤销请在电脑的 RustDesk 中关闭无人值守并断开已有连接，或更换密码。移除手机入口或撤销 CC Desk 配对，都不会撤销 RustDesk 授权。',
    },
    en: {
      title: 'Full desktop (RustDesk)',
      summary: 'Control the Windows desktop from Android independently of CC Desk session sharing.',
      host: 'Install official RustDesk on the Windows computer you want to control and point both clients at the same self-hosted server. Enable unattended access and set its password in Windows RustDesk security settings. CC Desk never reads that password.',
      phone: 'In CC Desk for Android, open Devices → Set up full desktop and enter the numeric ID shown on the computer. Complete authentication in RustDesk; only save credentials there on a trusted phone.',
      revoke: 'Disconnect in RustDesk. To revoke access, turn off unattended access and end existing connections on the computer, or change its password. Removing the CC Desk shortcut does not revoke remote access. Revoking CC Desk pairing does not revoke RustDesk access either.',
    },
  },
})
</script>

<template>
  <details class="whole-desktop-setup" data-whole-desktop-setup>
    <summary>{{ t('title') }}</summary>
    <p>{{ t('summary') }}</p>
    <ol>
      <li>{{ t('host') }}</li>
      <li>{{ t('phone') }}</li>
    </ol>
    <p>{{ t('revoke') }}</p>
  </details>
</template>

<style scoped>
.whole-desktop-setup {
  border: 1px solid var(--border-color);
  border-radius: var(--radius-md);
  padding: 0.75rem;
}
.whole-desktop-setup summary {
  cursor: pointer;
  font-weight: 600;
}
.whole-desktop-setup p,
.whole-desktop-setup li {
  margin-block: 0.5rem;
  line-height: 1.5;
}
</style>
