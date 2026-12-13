/**
 * runtimeStore 解耦与保护单测:
 * 1. switchTo 目标配置校验失败时绝不断开当前正在运行的节点;
 * 2. isProfileActive 仅对正在运行的 activeProfileId 返回 true,实现单配置粒度锁定。
 */
import { describe, it, expect, beforeEach, afterEach, vi } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import { useRuntimeStore } from "../src/stores/runtime";
import { newProfile } from "../src/lib/schema";
import { api } from "../src/lib/ipc";

describe("runtimeStore 选中态与运行态解耦", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("switchTo 目标配置校验失败时保持原节点运行,不调 stopRuntime/sysproxyDisable", async () => {
    vi.spyOn(api, "runtimeStatus").mockResolvedValue({ state: "running", profileId: "p-running" });
    const stopSpy = vi.spyOn(api, "stopRuntime").mockResolvedValue();
    const sysOffSpy = vi.spyOn(api, "sysproxyDisable").mockResolvedValue();

    const store = useRuntimeStore();
    await store.init();
    expect(store.phase).toBe("running");
    expect(store.activeProfileId).toBe("p-running");

    // 构造一个未填 host 的非法配置
    const invalid = newProfile("unfilled");
    const res = await store.switchTo(invalid, {
      sysProxyBypass: "localhost",
      autoSysProxy: true,
    });

    expect(res.ok).toBe(false);
    expect(res.issues.some((i) => i.severity === "error")).toBe(true);
    expect(stopSpy).not.toHaveBeenCalled();
    expect(sysOffSpy).not.toHaveBeenCalled();
    expect(store.phase).toBe("running");
    expect(store.activeProfileId).toBe("p-running");
  });

  it("isProfileActive 仅对当前活跃运行的节点返回 true", async () => {
    vi.spyOn(api, "runtimeStatus").mockResolvedValue({ state: "running", profileId: "node-a" });
    const store = useRuntimeStore();
    await store.init();

    expect(store.isProfileActive("node-a")).toBe(true);
    expect(store.isProfileActive("node-b")).toBe(false);
    expect(store.isProfileActive(null)).toBe(false);
  });
});
