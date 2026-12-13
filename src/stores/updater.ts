/**
 * updaterStore:检查更新、流式下载进度、校验结果与安装触发。
 */
import { defineStore } from "pinia";
import { ref } from "vue";
import {
  api,
  listen,
  type DownloadProgress,
  type DownloadResult,
  type UpdateInfo,
} from "../lib/ipc";

function errMsg(e: unknown): string {
  if (typeof e === "string") return e;
  const obj = e as { message?: string } | null;
  return obj?.message ?? String(e);
}

export const useUpdaterStore = defineStore("updater", () => {
  const currentVersion = ref("0.2.1");
  const checking = ref(false);
  const info = ref<UpdateInfo | null>(null);
  const error = ref("");
  const downloading = ref(false);
  const progress = ref<DownloadProgress | null>(null);
  const downloaded = ref<DownloadResult | null>(null);
  const dialogOpen = ref(false);
  const checkedOnce = ref(false);

  async function init() {
    try {
      currentVersion.value = await api.appVersion();
    } catch {
      /* 非 Tauri 环境回退默认 */
    }
    await listen<DownloadProgress>("update:progress", (p) => {
      progress.value = p;
    });
  }

  async function check(silent = false): Promise<UpdateInfo | null> {
    if (checking.value) return info.value;
    checking.value = true;
    if (!silent) error.value = "";
    try {
      const res = await api.checkUpdate();
      info.value = res;
      currentVersion.value = res.currentVersion;
      if (res.hasUpdate) {
        error.value = "";
      }
      return res;
    } catch (e) {
      if (!silent) {
        error.value = errMsg(e);
      }
      return null;
    } finally {
      checking.value = false;
    }
  }

  async function checkOnceSilent() {
    if (checkedOnce.value) return;
    checkedOnce.value = true;
    await check(true);
  }

  async function startDownload(): Promise<DownloadResult | null> {
    const asset = info.value?.asset;
    if (!asset || downloading.value) return null;
    downloading.value = true;
    error.value = "";
    downloaded.value = null;
    progress.value = { downloaded: 0, total: asset.size, percent: 0, stage: "downloading" };
    try {
      const res = await api.downloadUpdate(
        asset.downloadUrl,
        asset.name,
        asset.kind,
        info.value?.checksumUrl ?? null,
      );
      downloaded.value = res;
      return res;
    } catch (e) {
      error.value = errMsg(e);
      return null;
    } finally {
      downloading.value = false;
    }
  }

  async function cancelDownload() {
    try {
      await api.cancelUpdateDownload();
    } catch {
      /* ignore */
    }
  }

  async function install() {
    if (!downloaded.value) return;
    error.value = "";
    try {
      await api.installUpdate(downloaded.value.filePath, downloaded.value.kind);
    } catch (e) {
      error.value = errMsg(e);
    }
  }

  async function openReleasePage() {
    const url = info.value?.releaseUrl ?? "https://github.com/iamlinhui/naive-gui/releases";
    await api.openReleaseUrl(url);
  }

  function openDialog() {
    dialogOpen.value = true;
  }

  function closeDialog() {
    dialogOpen.value = false;
  }

  return {
    currentVersion,
    checking,
    info,
    error,
    downloading,
    progress,
    downloaded,
    dialogOpen,
    checkedOnce,
    init,
    check,
    checkOnceSilent,
    startDownload,
    cancelDownload,
    install,
    openReleasePage,
    openDialog,
    closeDialog,
  };
});
