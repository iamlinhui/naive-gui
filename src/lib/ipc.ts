/**
 * Tauri IPC 封装:类型化 invoke + 事件订阅(DESIGN.md §8)。
 * 测试/浏览器环境下退化为 no-op mock(vitest 中 lib 层不触达)。
 */

export interface ProfileFile { schemaVersion: number; profiles: unknown[] }
export interface AppSettings {
  language: string;
  theme: string;
  naiveBinaryPath: string | null;
  autoStartApp: boolean;
  autoConnectProfileId: string | null;
  minimizeToTray: boolean;
  setSystemProxyOnConnect: boolean;
  sysProxyBypass: string;
}
export interface SysproxyStatus { enable: boolean; host: string; port: number; bypass: string }
export type RuntimeState =
  | { state: "idle" }
  | { state: "starting"; profileId: string }
  | { state: "running"; profileId: string }
  | { state: "stopping"; profileId: string }
  | { state: "stopped"; profileId: string; reason: "user" | "crash" | "failed-to-start"; exitCode: number | null };
export interface LogEvent { profileId: string; ts: number; line: string }
export interface ListenEndpointIn {
  proto: string;
  addr: string;
  port: number;
  auth?: { user: string; pass: string };
}
export interface EndpointResult { proto: string; port: number; ok: boolean }
export type TestResult =
  | { result: "ok"; latencyMs: number }
  | { result: "local-tcp-fail" }
  | { result: "proxy-handshake-fail" }
  | { result: "tunnel-error"; detail: string }
  | { result: "timeout" };
export interface TestReport { l1: EndpointResult[]; l2: TestResult | null }

export type AssetKind = "windows-installer" | "windows-portable" | "macos-dmg" | "macos-portable";
export interface MatchedAsset {
  name: string;
  downloadUrl: string;
  size: number | null;
  kind: AssetKind;
}
export interface UpdateInfo {
  currentVersion: string;
  latestVersion: string;
  hasUpdate: boolean;
  releaseUrl: string;
  notes: string;
  publishedAt: string | null;
  asset: MatchedAsset | null;
  checksumUrl: string | null;
  viaProxy: boolean;
}
export interface DownloadProgress {
  downloaded: number;
  total: number | null;
  percent: number | null;
  stage: "downloading" | "verifying";
}
export interface DownloadResult {
  filePath: string;
  fileName: string;
  sha256: string;
  verified: boolean;
  kind: AssetKind;
}

/** @ts-ignore 运行时才存在 */
const hasTauri = typeof window !== "undefined" && !!(window as any).__TAURI_INTERNALS__;

async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!hasTauri) {
    throw new Error(`IPC 不可用(非 Tauri 环境):${cmd}`);
  }
  // 动态 import 避免 vitest 加载 @tauri-apps/api
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(cmd, args);
}

export const api = {
  listProfiles: () => invoke<ProfileFile>("list_profiles"),
  saveProfile: (profile: unknown) => invoke<void>("save_profile", { profile }),
  deleteProfile: (id: string) => invoke<void>("delete_profile", { id }),
  reorderProfiles: (ids: string[]) => invoke<void>("reorder_profiles", { ids }),

  startRuntime: (profileId: string, configJson: string, listen: ListenEndpointIn[], autoRestart: boolean) =>
    invoke<void>("start_runtime", { profileId, configJson, listen, autoRestart }),
  stopRuntime: () => invoke<void>("stop_runtime"),
  runtimeStatus: () => invoke<RuntimeState>("runtime_status"),
  appTrace: (line: string) => invoke<void>("app_trace", { line }),

  testConnectivity: (listen: ListenEndpointIn[]) => invoke<TestReport>("test_connectivity", { listen }),

  sysproxyStatus: () => invoke<SysproxyStatus>("sysproxy_status"),
  sysproxyEnable: (port: number, bypass: string) => invoke<void>("sysproxy_enable", { port, bypass }),
  sysproxyDisable: () => invoke<void>("sysproxy_disable"),
  /** 修复 UWP(Store 等)回环豁免:触发 UAC,一次永久生效;返回豁免包数 */
  fixUwpLoopback: () => invoke<{ ok: boolean; packages: number; failed: number }>("fix_uwp_loopback"),

  getSettings: () => invoke<AppSettings>("get_settings"),
  setSettings: (settings: AppSettings) => invoke<void>("set_settings", { settings }),

  detectNaiveBinary: (path: string) => invoke<{ ok: boolean; version?: string; error?: string }>("detect_naive_binary", { path }),
  /** 生效的 naive 二进制:显式路径或程序同目录自动发现;找不到时 path/source 为 null */
  resolveNaiveBinary: () => invoke<{ path: string | null; source: "explicit" | "bundled" | null }>("resolve_naive_binary"),
  /** 在系统文件管理器中打开数据根目录或 runtime 目录 */
  openDataDir: (subdir?: "runtime") => invoke<void>("open_data_dir", { subdir: subdir ?? null }),
  /** 打开文件选择框挑选 naive 内核 */
  pickNaiveBinary: () => invoke<string | null>("pick_naive_binary"),
  /** 生效数据目录(便携模式下为 <程序目录>/data) */
  getDataDir: () => invoke<{ path: string; portable: boolean }>("get_app_dir"),

  appVersion: () => invoke<string>("app_version"),
  checkUpdate: () => invoke<UpdateInfo>("check_update"),
  downloadUpdate: (url: string, fileName: string, kind: AssetKind, checksumUrl: string | null) =>
    invoke<DownloadResult>("download_update", { url, fileName, kind, checksumUrl }),
  cancelUpdateDownload: () => invoke<void>("cancel_update_download"),
  installUpdate: (filePath: string, kind: AssetKind) =>
    invoke<void>("install_update", { filePath, kind }),
  openReleaseUrl: (url: string) => invoke<void>("open_release_url", { url }),
};

/** 订阅 Rust → UI 事件;返回取消函数 */
export async function listen<T>(event: string, handler: (payload: T) => void): Promise<() => void> {
  if (!hasTauri) return () => {};
  const { listen } = await import("@tauri-apps/api/event");
  const un = await listen<T>(event, (e) => handler(e.payload));
  return un;
}
