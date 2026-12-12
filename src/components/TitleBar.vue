<script setup lang="ts">
import { computed } from "vue";
import { useSettingsStore } from "../stores/settings";
import { useUpdaterStore } from "../stores/updater";
import AppLogo from "./AppLogo.vue";

defineEmits<{ settings: [] }>();
const settingsStore = useSettingsStore();
const updaterStore = useUpdaterStore();

const themeTitle = computed(() => {
  const t = settingsStore.settings.theme;
  if (t === "dark") return "当前主题: 暗色（点击切换）";
  if (t === "light") return "当前主题: 亮色（点击切换）";
  return `当前主题: 跟随系统（${settingsStore.effectiveTheme === "dark" ? "暗色" : "亮色"}，点击切换）`;
});

async function minimize() {
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  await getCurrentWindow().minimize();
}
async function toggleMax() {
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  await getCurrentWindow().toggleMaximize();
}
async function closeApp() {
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  await getCurrentWindow().close();
}
</script>

<template>
  <header class="titlebar" data-tauri-drag-region>
    <AppLogo :size="20" />
    <span class="name" data-tauri-drag-region>NaïveProxy 客户端</span>
    <button
      v-if="!settingsStore.naiveBinary"
      class="badge warn"
      title="未检测到 naive 内核，点击前往设置"
      @click="$emit('settings')"
    >
      未检测到内核
    </button>
    <span class="spacer" data-tauri-drag-region></span>
    <button
      v-if="updaterStore.info?.hasUpdate"
      class="badge upd"
      title="发现新版本，点击查看更新详情"
      @click="updaterStore.openDialog()"
    >
      ↑ v{{ updaterStore.info.latestVersion }}
    </button>
    <button class="icon-btn" :title="themeTitle" @click="settingsStore.cycleTheme()">
      <svg v-if="settingsStore.settings.theme === 'dark'" width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
        <path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z" />
      </svg>
      <svg v-else-if="settingsStore.settings.theme === 'light'" width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
        <circle cx="12" cy="12" r="4" />
        <path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41" />
      </svg>
      <svg v-else width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
        <circle cx="12" cy="12" r="9" />
        <path d="M12 3v18a9 9 0 0 0 0-18z" fill="currentColor" stroke="none" />
      </svg>
    </button>
    <button class="icon-btn" title="设置" @click="$emit('settings')">
      <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
        <circle cx="12" cy="12" r="3" />
        <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33h.01a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51h.01a1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82v.01a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z" />
      </svg>
    </button>
    <button class="wbtn" title="最小化" @click="minimize">
      <svg width="11" height="11" viewBox="0 0 11 11"><rect x="1" y="5" width="9" height="1.2" fill="currentColor" /></svg>
    </button>
    <button class="wbtn" title="最大化/还原" @click="toggleMax">
      <svg width="11" height="11" viewBox="0 0 11 11" fill="none" stroke="currentColor" stroke-width="1.2">
        <rect x="1.5" y="1.5" width="8" height="8" />
      </svg>
    </button>
    <button class="wbtn close" title="关闭" @click="closeApp">
      <svg width="11" height="11" viewBox="0 0 11 11" fill="none" stroke="currentColor" stroke-width="1.2">
        <path d="M1.5 1.5 L9.5 9.5 M9.5 1.5 L1.5 9.5" />
      </svg>
    </button>
  </header>
</template>

<style scoped>
.titlebar { height: 40px; display: flex; align-items: center; gap: 9px; padding: 0 6px 0 14px;
  border-bottom: 1px solid var(--border); flex-shrink: 0; -webkit-user-select: none; }
.name { font-weight: 600; font-size: 12.5px; letter-spacing: .1px; }
.badge { display: inline-flex; align-items: center; gap: 6px; font-size: 11px;
  padding: 2px 9px; border-radius: 10px; cursor: pointer; transition: border-color .15s, color .15s; }
.badge.warn { color: var(--yellow); background: var(--yellow-bg); border: 1px solid var(--yellow-border); }
.badge.warn:hover { filter: brightness(1.1); }
.badge.upd { color: var(--green); background: rgba(24,160,88,.12); border: 1px solid rgba(24,160,88,.35); font-weight: 600; }
.badge.upd:hover { filter: brightness(1.15); }
.spacer { flex: 1; }
.icon-btn { width: 30px; height: 30px; border-radius: 6px; border: none; background: transparent;
  color: var(--text-dim); cursor: pointer; margin-right: 2px;
  display: inline-flex; align-items: center; justify-content: center; transition: background .15s, color .15s; }
.icon-btn:hover { background: var(--panel2); color: var(--text); }
.wbtn { width: 44px; height: 40px; border: none; background: transparent; color: var(--text-dim);
  cursor: pointer; display: inline-flex; align-items: center; justify-content: center; }
.wbtn:hover { background: var(--panel2); color: var(--text); }
.wbtn.close:hover { background: var(--red); color: #fff; }
</style>
