/**
 * updaterStore 单测:静默检查去重、手动检查报错、下载状态流转与失败回退。
 */
import { describe, it, expect, beforeEach, afterEach, vi } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import { useUpdaterStore } from "../src/stores/updater";
import { api, type UpdateInfo, type DownloadResult } from "../src/lib/ipc";

const sampleUpdate: UpdateInfo = {
  currentVersion: "0.2.0",
  latestVersion: "0.3.0",
  hasUpdate: true,
  releaseUrl: "https://github.com/iamlinhui/naive-gui/releases/tag/v0.3.0",
  notes: "修复若干问题",
  publishedAt: "2026-12-12T10:00:00Z",
  asset: {
    name: "naive-gui-0.3.0-windows-setup.exe",
    downloadUrl: "https://github.com/iamlinhui/naive-gui/releases/download/v0.3.0/naive-gui-0.3.0-windows-setup.exe",
    size: 1024 * 1024 * 12,
    kind: "windows-installer",
  },
  checksumUrl: "https://github.com/iamlinhui/naive-gui/releases/download/v0.3.0/checksums.txt",
  viaProxy: true,
};

describe("updaterStore", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("checkOnceSilent 仅触发一次,且出错时不污染 error 状态", async () => {
    const spy = vi.spyOn(api, "checkUpdate").mockRejectedValue(new Error("network down"));
    const store = useUpdaterStore();

    await store.checkOnceSilent();
    await store.checkOnceSilent();

    expect(spy).toHaveBeenCalledTimes(1);
    expect(store.error).toBe("");
    expect(store.checking).toBe(false);
  });

  it("手动 check 发现更新与报错处理", async () => {
    const store = useUpdaterStore();
    vi.spyOn(api, "checkUpdate").mockRejectedValueOnce({ message: "超时" });
    const failed = await store.check(false);
    expect(failed).toBeNull();
    expect(store.error).toBe("超时");

    vi.spyOn(api, "checkUpdate").mockResolvedValueOnce(sampleUpdate);
    const ok = await store.check(false);
    expect(ok?.latestVersion).toBe("0.3.0");
    expect(store.error).toBe("");
    expect(store.info?.hasUpdate).toBe(true);
  });

  it("startDownload 正常完成与失败回退", async () => {
    const store = useUpdaterStore();
    store.info = sampleUpdate;

    const dlRes: DownloadResult = {
      filePath: "C:\\Users\\test\\Downloads\\naive-gui-0.3.0-windows-setup.exe",
      fileName: "naive-gui-0.3.0-windows-setup.exe",
      sha256: "abc",
      verified: true,
      kind: "windows-installer",
    };
    const dlSpy = vi.spyOn(api, "downloadUpdate").mockResolvedValueOnce(dlRes);
    const r1 = await store.startDownload();
    expect(dlSpy).toHaveBeenCalledWith(
      sampleUpdate.asset!.downloadUrl,
      sampleUpdate.asset!.name,
      sampleUpdate.asset!.kind,
      sampleUpdate.checksumUrl,
    );
    expect(r1?.verified).toBe(true);
    expect(store.downloaded).toEqual(dlRes);
    expect(store.downloading).toBe(false);

    vi.spyOn(api, "downloadUpdate").mockRejectedValueOnce({ message: "已取消下载" });
    const r2 = await store.startDownload();
    expect(r2).toBeNull();
    expect(store.error).toBe("已取消下载");
    expect(store.downloading).toBe(false);
  });
});
