<script setup lang="ts">
import { computed } from "vue";
import { NButton, NSwitch, useMessage } from "naive-ui";
import { useProfilesStore } from "../stores/profiles";
import { useRuntimeStore } from "../stores/runtime";
import { useSettingsStore } from "../stores/settings";
import { renderConfig } from "../lib/render";
import { hasErrors, validateProfile } from "../lib/validate";
import { api } from "../lib/ipc";

const profilesStore = useProfilesStore();
const runtimeStore = useRuntimeStore();
const settingsStore = useSettingsStore();
const message = useMessage();

const activeProfile = computed(() => {
  const aid = runtimeStore.activeProfileId;
  if (aid) {
    return profilesStore.profiles.find((p) => p.id === aid) ?? profilesStore.current;
  }
  return profilesStore.current;
});

const dotClass = computed(() =>
  runtimeStore.phase === "running" ? "green" :
  runtimeStore.phase === "starting" || runtimeStore.phase === "stopping" ? "yellow" :
  runtimeStore.phase === "failed" ? "red" : "",
);

const statusText = computed(() => {
  switch (runtimeStore.phase) {
    case "idle": return "未连接";
    case "starting": return "连接中…";
    case "running": return "运行中";
    case "stopping": return "停止中…";
    case "failed": return "连接失败";
  }
});

const statusColor = computed(() =>
  runtimeStore.phase === "running" ? "var(--green)" :
  runtimeStore.phase === "starting" || runtimeStore.phase === "stopping" ? "var(--yellow)" :
  runtimeStore.phase === "failed" ? "var(--red)" : "var(--text)",
);

const sysProxyOn = computed(() => !!settingsStore.sysproxy?.enable);

const viewingOtherWhileRunning = computed(
  () =>
    runtimeStore.phase === "running" &&
    !!profilesStore.current &&
    profilesStore.current.id !== runtimeStore.activeProfileId,
);

/** 测试未通过时的简短原因(状态栏第二行) */
const testFailText = computed(() => {
  const l2 = runtimeStore.lastReport?.l2;
  if (!l2 || l2.result === "ok") return "";
  if (l2.result === "local-tcp-fail") return "连通检查失败: 本地端口不可达";
  if (l2.result === "timeout") return "连通检查失败: 隧道超时";
  if (l2.result === "proxy-handshake-fail") return "连通检查失败: 代理握手或认证失败";
  return `连通检查失败: ${l2.detail}`;
});

const subTitle = computed(() => {
  const p = activeProfile.value;
  if (p && (runtimeStore.phase === "running" || runtimeStore.phase === "starting")) {
    return renderConfig(p).listen.join(" · ");
  }
  return subText.value;
});

const subText = computed(() => {
  if (runtimeStore.phase === "running" || runtimeStore.phase === "starting") {
    if (runtimeStore.testing) return "正在检测隧道连通性…";
    if (testFailText.value) return testFailText.value;
    const p = activeProfile.value;
    if (p) {
      if (sysProxyOn.value) return `${p.name} · 系统代理已开启`;
      const ports = p.listen.map((l) => l.port).join("/");
      return `${p.name} · 仅本地代理（端口 ${ports}）`;
    }
  }
  if (runtimeStore.phase === "failed") return runtimeStore.stopReason || "详见日志与测速";
  return settingsStore.naiveBinary ? "准备就绪 · 点击右侧「连接」开始" : "未检测到内核，请点击右上角设置";
});

async function mainAction() {
  if (runtimeStore.phase === "running" || runtimeStore.phase === "starting") {
    await runtimeStore.disconnect(true);
    await settingsStore.refreshSysproxy();
    message.info("已停止连接，系统代理已还原");
    return;
  }
  const p = profilesStore.current;
  if (!p) return;
  if (hasErrors(validateProfile(p))) {
    message.error("请先修正配置中的错误后再连接");
    return;
  }
  // 连接前自动保存未落盘改动,避免忘记点保存导致重启丢失
  if (profilesStore.isUnsaved(p.id)) {
    await profilesStore.save({ ...p });
  }
  const r = await runtimeStore.connect(p, {
    sysProxyBypass: settingsStore.settings.sysProxyBypass,
    autoSysProxy: settingsStore.settings.setSystemProxyOnConnect,
    onSysProxy: () => settingsStore.refreshSysproxy(),
  });
  if (r.ok) {
    message.success("已连接" + (sysProxyOn.value ? " · 系统代理已开启" : ""));
    await runtimeStore.runTest(p.listen);
    await settingsStore.refreshSysproxy();
  } else {
    message.error(r.issues.some((i) => i.severity === "error") ? "配置有误，请检查表单" : "连接失败，详见日志与测速");
  }
}

async function switchToCurrent() {
  const p = profilesStore.current;
  if (!p || runtimeStore.isBusy) return;
  if (hasErrors(validateProfile(p))) {
    message.error("当前选中的配置有误，请先修正后再切换");
    return;
  }
  if (profilesStore.isUnsaved(p.id)) {
    await profilesStore.save({ ...p });
  }
  const r = await runtimeStore.switchTo(p, {
    sysProxyBypass: settingsStore.settings.sysProxyBypass,
    autoSysProxy: settingsStore.settings.setSystemProxyOnConnect,
    onSysProxy: () => settingsStore.refreshSysproxy(),
  });
  if (r.ok) {
    message.success(`已切换至「${p.name}」`);
    await runtimeStore.runTest(p.listen);
    await settingsStore.refreshSysproxy();
  } else {
    message.error(r.issues.some((i) => i.severity === "error") ? "配置有误，未切换" : "切换连接失败，详见日志与测速");
  }
}

async function retestActive() {
  const p = activeProfile.value;
  if (!p || !runtimeStore.isRunning || runtimeStore.testing) return;
  const r = await runtimeStore.runTest(p.listen);
  const l2 = r?.l2;
  if (!l2) return;
  if (l2.result === "ok") {
    message.success(`✓ 隧道连通 ${l2.latencyMs}ms`);
  } else {
    message.error(testFailText.value || "连通检查失败");
  }
}

async function toggleSysProxy() {
  if (sysProxyOn.value) {
    await api.sysproxyDisable();
  } else {
    const p = activeProfile.value;
    const httpEp = p?.listen.find((l) => l.proto === "http");
    if (!httpEp) {
      message.warning("当前配置未开启 HTTP 代理端口，请在「基本配置 → 本地代理」开启");
      return;
    }
    await api.sysproxyEnable(httpEp.port, settingsStore.settings.sysProxyBypass);
  }
  await settingsStore.refreshSysproxy();
  message.info(sysProxyOn.value ? "系统代理已开启" : "系统代理已还原");
}
</script>

<template>
  <footer class="statusbar">
    <div class="st-dot" :class="dotClass"></div>
    <div class="st-main">
      <div class="st-text" :style="{ color: statusColor }">{{ statusText }}</div>
      <div class="st-sub" :title="subTitle">{{ subText }}</div>
    </div>
    <span class="spacer"></span>
    <div class="sysproxy-toggle">
      <span>系统代理</span>
      <n-switch :value="sysProxyOn" size="small" :disabled="!runtimeStore.isRunning" @update:value="toggleSysProxy" />
    </div>
    <n-button
      v-if="viewingOtherWhileRunning"
      size="small"
      type="primary"
      :disabled="runtimeStore.switching"
      @click="switchToCurrent"
    >
      <span class="switch-lbl">⇄ 切换至「{{ profilesStore.current?.name }}」</span>
    </n-button>
    <n-button
      v-else-if="runtimeStore.phase === 'running'"
      size="small"
      secondary
      :loading="runtimeStore.testing"
      @click="retestActive"
    >
      测速
    </n-button>
    <n-button v-if="runtimeStore.phase === 'starting' || runtimeStore.phase === 'stopping'"
      size="small" type="warning" disabled loading>
      {{ runtimeStore.phase === 'starting' ? '连接中…' : '停止中…' }}
    </n-button>
    <n-button size="small" type="error" secondary v-else-if="runtimeStore.phase === 'running'" @click="mainAction">
      ■ 断开
    </n-button>
    <n-button size="small" type="error" v-else-if="runtimeStore.phase === 'failed'" @click="mainAction">
      ↻ 重试
    </n-button>
    <n-button size="small" type="primary" v-else :disabled="runtimeStore.switching || !profilesStore.current" @click="mainAction">
      ▶ 连接
    </n-button>
  </footer>
</template>

<style scoped>
.statusbar { height: 62px; border-top: 1px solid var(--border); display: flex; align-items: center;
  gap: 12px; padding: 0 18px; flex-shrink: 0; position: relative; }
.st-dot { width: 10px; height: 10px; border-radius: 50%; background: var(--text-faint); flex-shrink: 0; }
.st-dot.green { background: var(--green); box-shadow: 0 0 10px var(--green-glow); }
.st-dot.yellow { background: var(--yellow); animation: pulse 1.2s infinite; }
.st-dot.red { background: var(--red); }
@keyframes pulse { 50% { opacity: .3; } }
.st-main { min-width: 0; flex: 1; }
.st-text { font-weight: 600; }
.st-sub { font-size: 12px; color: var(--text-dim);
  overflow: hidden; text-overflow: ellipsis; white-space: nowrap; max-width: 420px; }
.sysproxy-toggle { display: flex; align-items: center; gap: 8px; font-size: 12px; color: var(--text-dim);
  flex-shrink: 0; }
.switch-lbl { display: inline-block; max-width: 150px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; vertical-align: bottom; }
</style>
