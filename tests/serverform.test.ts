/**
 * 回归:ServerForm 对无 auth 的 hop 渲染不崩溃、清空 auth 归位 undefined;
 * AdvancedForm 切换至多跳档案时自动展开代理链编辑区。
 */
import { describe, it, expect } from "vitest";
import { nextTick } from "vue";
import { mount } from "@vue/test-utils";
import ServerForm from "../src/components/profile/ServerForm.vue";
import AdvancedForm from "../src/components/profile/AdvancedForm.vue";
import { newProfile } from "../src/lib/schema";

describe("ServerForm 渲染安全与 auth 清理", () => {
  it("newProfile(无 auth)挂载不抛错", () => {
    const p = newProfile("t");
    expect(p.server[0].auth).toBeUndefined();
    expect(() => mount(ServerForm, { props: { profile: p, issues: [] } })).not.toThrow();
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

describe("AdvancedForm 多跳代理链联动", () => {
  it("切换 profile prop 到多跳档案时自动展开多跳代理链", async () => {
    const p1 = newProfile("single");
    const p2 = newProfile("multi");
    p2.server = [
      { scheme: "quic", host: "front.example", port: 443 },
      { scheme: "https", host: "end.example", port: 443 },
    ];
    const w = mount(AdvancedForm, { props: { profile: p1, issues: [] } });
    expect(w.findAll(".hop").length).toBe(0);

    await w.setProps({ profile: p2 });
    await nextTick();
    expect(w.findAll(".hop").length).toBe(2);
  });
});
