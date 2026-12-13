/**
 * 回归:ServerForm 对无 auth 的 hop 渲染不崩溃、清空 auth 归位 undefined、
 * 默认只展示 HTTPS/QUIC 协议并对已导入的 http/socks 兼容展示。
 */
import { describe, it, expect } from "vitest";
import { mount } from "@vue/test-utils";
import ServerForm from "../src/components/profile/ServerForm.vue";
import { newProfile } from "../src/lib/schema";

describe("ServerForm 渲染安全、auth 清理与协议选项", () => {
  it("newProfile(无 auth)挂载不抛错且默认仅展示 HTTPS 与 QUIC", () => {
    const p = newProfile("t");
    expect(p.server[0].auth).toBeUndefined();
    const w = mount(ServerForm, { props: { profile: p, issues: [] } });
    const html = w.html();
    expect(html).toContain("HTTPS");
    expect(html).toContain("QUIC");
    expect(html).not.toContain(">SOCKS<");
  });

  it("导入 socks 配置时自动兼容展示 SOCKS 选项", () => {
    const p = newProfile("legacy");
    p.server[0].scheme = "socks";
    const w = mount(ServerForm, { props: { profile: p, issues: [] } });
    expect(w.html()).toContain("SOCKS");
  });

  it("有 auth 的 profile 正常挂载且显示用户名", () => {
    const p = newProfile("t");
    p.server[0].auth = { user: "alice", pass: "secret" };
    const w = mount(ServerForm, { props: { profile: p, issues: [] } });
    expect(w.html()).toContain("alice");
  });

  it("清空用户名与密码后 hop.auth 回到 undefined", async () => {
    const p = newProfile("t");
    p.server[0].auth = { user: "alice", pass: "secret" };
    const w = mount(ServerForm, { props: { profile: p, issues: [] } });
    const inputs = w.findAll("input");
    const userInput = inputs.find((i) => (i.element as HTMLInputElement).value === "alice");
    const passInput = inputs.find((i) => (i.element as HTMLInputElement).value === "secret");
    expect(userInput).toBeDefined();
    expect(passInput).toBeDefined();

    await userInput!.setValue("");
    await passInput!.setValue("");
    expect(p.server[0].auth).toBeUndefined();
  });
});
