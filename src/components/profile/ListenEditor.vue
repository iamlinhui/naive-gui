<script setup lang="ts">
import { computed } from "vue";
import { NInputNumber, NSwitch, NButton } from "naive-ui";
import type { Profile } from "../../lib/schema";
import type { ValidationIssue } from "../../lib/validate";

const props = defineProps<{ profile: Profile; issues: ValidationIssue[] }>();
const emit = defineEmits<{ change: []; gotoAdv: [] }>();

const httpEp = computed(() => props.profile.listen.find((l) => l.proto === "http"));
const socksEp = computed(() => props.profile.listen.find((l) => l.proto === "socks"));

const lanShare = computed({
  get: () => props.profile.listen.some((l) => l.addr === "0.0.0.0"),
  set: (on: boolean) => {
    const nextAddr = on ? "0.0.0.0" : "127.0.0.1";
    for (const l of props.profile.listen) {
      if (l.addr !== "::1" && l.addr !== "::") {
        l.addr = nextAddr;
      }
    }
    emit("change");
  },
});

function toggleHttp(on: boolean) {
  if (on && !httpEp.value) {
    props.profile.listen.push({
      proto: "http",
      addr: lanShare.value ? "0.0.0.0" : "127.0.0.1",
      port: 8080,
    });
    emit("change");
  }
}

function toggleSocks(on: boolean) {
  if (on && !socksEp.value) {
    props.profile.listen.unshift({
      proto: "socks",
      addr: lanShare.value ? "0.0.0.0" : "127.0.0.1",
      port: 1080,
    });
    emit("change");
  }
}

function updateHttpPort(v: number | null) {
  if (httpEp.value && v !== null) {
    httpEp.value.port = v;
    emit("change");
  }
}

function updateSocksPort(v: number | null) {
  if (socksEp.value && v !== null) {
    socksEp.value.port = v;
    emit("change");
  }
}

const hasCustomListen = computed(() => {
  const l = props.profile.listen;
  return (
    l.length > 2 ||
    l.some((x) => x.addr === "::1" || x.addr === "::" || x.proto === "redir" || !!x.auth) ||
    l.filter((x) => x.proto === "http").length > 1 ||
    l.filter((x) => x.proto === "socks").length > 1
  );
});

const listenErrors = computed(() =>
  props.issues.filter((x) => x.kind === "listen" && x.severity === "error"),
);
</script>

<template>
  <div class="card">
    <div class="card-title">本地代理 <span class="hint" style="margin: 0">一般保持默认即可</span></div>

    <div class="field-row wide">
      <label>HTTP 端口</label>
      <template v-if="httpEp">
        <n-input-number :value="httpEp.port" :min="1" :max="65535" size="small" style="width: 140px"
          :show-button="false" @update:value="updateHttpPort" />
        <span class="hint">用于系统代理（默认 8080）</span>
      </template>
      <template v-else>
        <n-switch :value="false" size="small" @update:value="toggleHttp" />
        <span class="hint">开启后可用于「系统代理」</span>
      </template>
    </div>

    <div class="field-row wide">
      <label>SOCKS5 端口</label>
      <template v-if="socksEp">
        <n-input-number :value="socksEp.port" :min="1" :max="65535" size="small" style="width: 140px"
          :show-button="false" @update:value="updateSocksPort" />
        <span class="hint">应用直连常用端口（默认 1080）</span>
      </template>
      <template v-else>
        <n-switch :value="false" size="small" @update:value="toggleSocks" />
        <span class="hint">开启 SOCKS5 本地代理端口</span>
      </template>
    </div>

    <div class="field-row wide">
      <label>允许局域网连接</label>
      <n-switch v-model:value="lanShare" size="small" />
      <span class="hint">允许同一 Wi-Fi 下的手机或其他设备使用此代理</span>
    </div>

    <div v-for="(err, idx) in listenErrors" :key="idx" class="hint err" style="margin-top: 6px">
      {{ err.message }}
    </div>

    <div class="custom-tip" v-if="hasCustomListen">
      <span>当前包含自定义监听端点</span>
      <n-button size="tiny" text type="info" @click="emit('gotoAdv')">展开下方「高级选项」管理 ↓</n-button>
    </div>

    <div class="note">ⓘ 开启系统代理后，浏览器等软件会自动使用这里的端口上网。</div>
  </div>
</template>

<style scoped>
.custom-tip { margin-top: 10px; padding-top: 10px; border-top: 1px dashed var(--border);
  display: flex; align-items: center; gap: 8px; font-size: 12px; color: var(--text-dim); }
</style>
