<script setup lang="ts">
import { computed } from "vue";
import { NModal, NCard, NButton, NProgress, NAlert, NSpace, NTag, useMessage } from "naive-ui";
import { useUpdaterStore } from "../stores/updater";
import type { AssetKind } from "../lib/ipc";

const updater = useUpdaterStore();
const message = useMessage();

function formatBytes(bytes: number | null | undefined): string {
  if (!bytes || bytes <= 0) return "";
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function kindLabel(kind: AssetKind): string {
  switch (kind) {
    case "windows-installer": return "Windows 安装包";
    case "windows-portable": return "Windows 便携包";
    case "macos-dmg": return "macOS 安装镜像 (.dmg)";
    case "macos-portable": return "macOS 便携包";
  }
}

const pct = computed(() => updater.progress?.percent ?? 0);

const progressText = computed(() => {
  const p = updater.progress;
  if (!p) return "";
  if (p.stage === "verifying") return "正在校验文件完整性…";
  const done = formatBytes(p.downloaded);
  const total = formatBytes(p.total);
  return total ? `已下载 ${done} / ${total}` : `已下载 ${done}`;
});

const installBtnText = computed(() => {
  const k = updater.downloaded?.kind;
  if (k === "windows-installer") return "立即安装并重启";
  if (k === "macos-dmg") return "打开安装镜像";
  return "打开下载目录";
});

const postTip = computed(() => {
  const k = updater.downloaded?.kind;
  if (k === "windows-installer") {
    return "点击安装将自动断开当前连接并退出程序，随后启动安装向导。";
  }
  if (k === "macos-dmg") {
    return "打开镜像后将 NaiveGUI 拖入「应用程序」覆盖即可（首次运行若遇拦截请右键 → 打开）。";
  }
  if (k === "windows-portable") {
    return "解压新压缩包并覆盖当前程序文件即可，data 目录中的配置会自动保留。";
  }
  return "解压后替换 NaiveGUI.app 即可，同级 data 目录中的配置会自动保留。";
});

async function handleDownload() {
  const res = await updater.startDownload();
  if (res) {
    message.success(res.verified ? "下载并校验完成" : "下载完成");
  }
}

async function handleInstall() {
  await updater.install();
  if (!updater.error && updater.downloaded?.kind !== "windows-installer") {
    updater.closeDialog();
  }
}

async function handleOpenBrowser() {
  try {
    await updater.openReleasePage();
  } catch (e) {
    message.error(String(e));
  }
}

function handleClose() {
  if (updater.downloading) return;
  updater.closeDialog();
}
</script>

<template>
  <n-modal :show="true" :mask-closable="!updater.downloading" @update:show="(v: boolean) => { if (!v) handleClose(); }">
    <n-card title="发现新版本" style="width: 480px" :bordered="false" :closable="!updater.downloading" @close="handleClose">
      <div class="ver-row">
        <n-tag size="small" :bordered="false">当前 v{{ updater.info?.currentVersion || updater.currentVersion }}</n-tag>
        <span class="arrow">→</span>
        <n-tag size="small" type="success" :bordered="false">最新 v{{ updater.info?.latestVersion }}</n-tag>
        <span class="asset-tag" v-if="updater.info?.asset">
          已匹配: {{ kindLabel(updater.info.asset.kind) }}
          <template v-if="updater.info.asset.size">({{ formatBytes(updater.info.asset.size) }})</template>
        </span>
      </div>

      <div class="notes-box">
        {{ updater.info?.notes || "本次更新包含功能优化与稳定性改进。" }}
      </div>

      <div v-if="updater.downloading" class="dl-box">
        <n-progress type="line" :percentage="pct" :processing="true" indicator-placement="inside" />
        <div class="dl-sub">{{ progressText }}</div>
      </div>

      <n-alert
        v-else-if="updater.downloaded"
        type="success"
        style="margin-top: 12px"
      >
        <div class="done-title">
          {{ updater.downloaded.verified ? "✓ 文件校验通过" : "✓ 下载完成" }}：{{ updater.downloaded.fileName }}
        </div>
        <div class="done-tip">{{ postTip }}</div>
      </n-alert>

      <n-alert v-if="updater.error" type="error" style="margin-top: 12px">
        {{ updater.error }}
      </n-alert>

      <template #footer>
        <n-space justify="end">
          <template v-if="updater.downloading">
            <n-button @click="updater.cancelDownload()">取消下载</n-button>
          </template>
          <template v-else-if="updater.downloaded">
            <n-button @click="handleClose">{{ updater.downloaded.kind === "windows-installer" ? "稍后安装" : "关闭" }}</n-button>
            <n-button type="primary" @click="handleInstall">{{ installBtnText }}</n-button>
          </template>
          <template v-else>
            <n-button @click="handleClose">以后再说</n-button>
            <n-button secondary @click="handleOpenBrowser">去 GitHub 查看</n-button>
            <n-button v-if="updater.info?.asset" type="primary" @click="handleDownload">
              立即下载更新
            </n-button>
            <n-button v-else type="primary" @click="handleOpenBrowser">
              前往下载页
            </n-button>
          </template>
        </n-space>
      </template>
    </n-card>
  </n-modal>
</template>

<style scoped>
.ver-row { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; margin-bottom: 12px; }
.arrow { color: var(--text-faint); font-size: 12px; }
.asset-tag { font-size: 12px; color: var(--text-dim); margin-left: auto; }
.notes-box { background: var(--panel2); border: 1px solid var(--border); border-radius: 6px;
  padding: 10px 12px; font-size: 12.5px; line-height: 1.7; color: var(--text-dim);
  max-height: 180px; overflow-y: auto; white-space: pre-wrap; user-select: text; }
.dl-box { margin-top: 14px; }
.dl-sub { margin-top: 6px; font-size: 12px; color: var(--text-dim); }
.done-title { font-weight: 600; font-size: 12.5px; word-break: break-all; }
.done-tip { font-size: 12px; margin-top: 4px; opacity: .9; }
</style>
