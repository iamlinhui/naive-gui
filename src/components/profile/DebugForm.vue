<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import { NButton, useMessage } from "naive-ui";
import { useRuntimeStore } from "../../stores/runtime";
import { useProfilesStore } from "../../stores/profiles";
import { api } from "../../lib/ipc";
import type { Profile } from "../../lib/schema";
import type { ValidationIssue } from "../../lib/validate";

const props = defineProps<{ profile: Profile; issues: ValidationIssue[] }>();
const runtimeStore = useRuntimeStore();
const profilesStore = useProfilesStore();
const message = useMessage();

const logEl = ref<HTMLElement | null>(null);

watch(
  () => runtimeStore.logs.length,
  async () => {
    if (runtimeStore.autoScroll) {
      await nextTick();
      if (logEl.value) logEl.value.scrollTop = logEl.value.scrollHeight;
    }
  },
);

function ts(t: number) {
  return new Date(t * 1000).toTimeString().slice(0, 8);
}

function lineCls(line: string) {
  if (line.includes("Listening on ")) return "ok";
  if (line.includes("Failed to listen") || line.includes("Invalid") || line.startsWith("[连通性测试] 失败")) return "er";
  return "dim";
}

const isCurrentRunning = computed(
  () => runtimeStore.isRunning && runtimeStore.activeProfileId === props.profile.id,
);

const activeProfileName = computed(() => {
  const aid = runtimeStore.activeProfileId;
  if (!aid) return "";
  return profilesStore.profiles.find((p) => p.id === aid)?.name ?? "";
});

const otherRunningLogTag = computed(() => {
  if (!runtimeStore.isRunning || !runtimeStore.activeProfileId) return "";
  if (runtimeStore.activeProfileId === props.profile.id) return "";
  return activeProfileName.value ? `（当前运行：${activeProfileName.value}）` : "";
});

const testSummary = computed(() => {
  if (runtimeStore.testing) return { ok: null, text: "正在检测本地端口与服务器连通性…" };
  const r = runtimeStore.lastReport;
  if (!r || !r.l2) return { ok: null, text: "尚未测试（连接后会自动检测，也可点击右上角手动测试）" };
  const l2 = r.l2;
  if (l2.result === "ok") {
    return { ok: true, text: `✓ 隧道连通正常，延迟 ${l2.latencyMs} ms` };
  }
  const text =
    l2.result === "local-tcp-fail" ? "✕ 本地端口不可达" :
    l2.result === "proxy-handshake-fail" ? "✕ 代理握手或认证失败，请核对用户名和密码" :
    l2.result === "timeout" ? "✕ 连接超时，服务器无响应" :
    `✕ 连接异常: ${l2.detail}`;
  return { ok: false, text };
});

const localPortLine = computed(() => {
  const r = runtimeStore.lastReport;
  if (!r?.l1?.length) return "";
  return "本地端口: " + r.l1.map((e) => `${e.proto.toUpperCase()} ${e.port} ${e.ok ? "✓" : "✕"}`).join(" · ");
});

async function runNow() {
  if (!isCurrentRunning.value || runtimeStore.testing) return;
  const r = await runtimeStore.runTest(props.profile.listen);
  const l2 = r?.l2;
  if (!l2) return;
  if (l2.result === "ok") {
    message.success(`✓ 隧道连通 ${l2.latencyMs}ms`);
  } else {
    message.error(l2.result === "tunnel-error" ? `✕ ${l2.detail}` : `✕ 测试失败 (${l2.result})`);
  }
}

async function openLogDir() {
  try {
    await api.openDataDir("runtime");
  } catch (e) {
    message.error(String(e));
  }
}
</script>

<template>
  <div class="card">
    <div class="card-title">
      连通性测试
      <n-button
        size="tiny"
        secondary
        style="margin-left: auto"
        :disabled="!isCurrentRunning"
        :loading="runtimeStore.testing"
        @click="runNow"
      >
        立即测试
      </n-button>
    </div>
    <div class="test-line" :class="testSummary.ok === true ? 'ok' : testSummary.ok === false ? 'er' : ''">
      {{ testSummary.text }}
    </div>
    <div class="test-sub" v-if="localPortLine">{{ localPortLine }}</div>
  </div>

  <div class="logbar">
    <span class="ttl">运行日志<span v-if="otherRunningLogTag" class="log-tag">{{ otherRunningLogTag }}</span></span>
    <n-button size="tiny" secondary @click="openLogDir">打开日志目录</n-button>
    <n-button size="tiny" secondary @click="runtimeStore.autoScroll = !runtimeStore.autoScroll">
      {{ runtimeStore.autoScroll ? "⏸ 暂停滚动" : "▶ 恢复滚动" }}
    </n-button>
    <n-button size="tiny" secondary @click="runtimeStore.clearLogs()">清空</n-button>
  </div>
  <div class="log" ref="logEl">
    <div v-if="runtimeStore.logs.length === 0" class="empty-log">等待连接（连接后将在此实时显示内核输出）</div>
    <div v-for="(l, i) in runtimeStore.logs" :key="i">
      <span class="ts">{{ ts(l.ts) }}</span><span :class="lineCls(l.line)">{{ l.line }}</span>
    </div>
  </div>
</template>

<style scoped>
.logbar { display: flex; gap: 6px; margin-bottom: 8px; align-items: center; }
.logbar .ttl { font-weight: 600; margin-right: auto; font-size: 13px; }
.log-tag { font-weight: 400; font-size: 11.5px; color: var(--text-dim); margin-left: 6px; }
.log { background: var(--log-bg, #0c0c10); border: 1px solid var(--border); border-radius: var(--radius);
  height: 300px; overflow-y: auto; padding: 10px 12px;
  font-family: "Cascadia Code", Consolas, monospace; font-size: 12px; line-height: 1.75; user-select: text; }
.app.light .log, :global(.light) .log { background: #f4f5f7; }
.empty-log { color: var(--text-faint); }
.ts { color: var(--text-faint); margin-right: 8px; }
.ok { color: var(--green); }
.er { color: var(--red); }
.dim { color: var(--text-dim); }
.test-line { font-size: 13px; color: var(--text-dim); word-break: break-word; }
.test-line.ok { color: var(--green); font-weight: 600; }
.test-line.er { color: var(--red); }
.test-sub { font-size: 11.5px; color: var(--text-faint); margin-top: 6px; }
</style>
