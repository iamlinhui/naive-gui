<script setup lang="ts">
import { computed } from "vue";
import { NInput, NInputNumber, NRadioGroup, NRadioButton, NButton } from "naive-ui";
import type { Profile } from "../../lib/schema";
import type { ValidationIssue } from "../../lib/validate";

const props = defineProps<{ profile: Profile; issues: ValidationIssue[] }>();
const emit = defineEmits<{ change: []; gotoAdv: [] }>();

const hop = computed(() => props.profile.server[0]);

function updateAuth(patch: { user?: string; pass?: string }) {
  const nextUser = patch.user ?? hop.value.auth?.user ?? "";
  const nextPass = patch.pass ?? hop.value.auth?.pass ?? "";
  if (nextUser === "" && nextPass === "") {
    hop.value.auth = undefined;
  } else {
    hop.value.auth = { user: nextUser, pass: nextPass };
  }
}

const authUser = computed({
  get: () => hop.value.auth?.user ?? "",
  set: (v: string) => updateAuth({ user: v }),
});
const authPass = computed({
  get: () => hop.value.auth?.pass ?? "",
  set: (v: string) => updateAuth({ pass: v }),
});

const SCHEMES = [
  { label: "HTTPS (推荐)", value: "https" },
  { label: "QUIC", value: "quic" },
  { label: "HTTP", value: "http" },
  { label: "SOCKS", value: "socks" },
] as const;

function setScheme(s: string) {
  hop.value.scheme = s as typeof hop.value.scheme;
  emit("change");
}

const hopIssue = (i: number) =>
  props.issues.find((x) => x.kind === "hop" && x.index === i && x.severity === "error");
</script>

<template>
  <div class="card">
    <div class="card-title">服务器信息</div>
    <div class="field-row">
      <label>协议</label>
      <n-radio-group :value="hop.scheme" size="small" @update:value="setScheme">
        <n-radio-button v-for="s in SCHEMES" :key="s.value" :value="s.value" :label="s.label" />
      </n-radio-group>
      <span class="hint" v-if="hop.scheme === 'quic'">HTTP/3 模式 · 推荐先测速验证</span>
    </div>
    <div class="field-row">
      <label>地址</label>
      <n-input v-model:value="hop.host" placeholder="example.com 或服务器 IP" size="small"
        :status="hopIssue(0)?.code === 'V-P-02' ? 'error' : undefined" style="flex: 1"
        @update:value="emit('change')" />
      <n-input-number v-model:value="hop.port" :min="1" :max="65535" size="small" style="width: 100px"
        placeholder="443" :show-button="false" @update:value="emit('change')" />
    </div>
    <div class="field-row">
      <label>账号</label>
      <n-input v-model:value="authUser" placeholder="用户名" size="small" style="width: 160px"
        @update:value="emit('change')" />
      <n-input v-model:value="authPass" type="password" placeholder="密码" size="small"
        style="flex: 1" show-password-on="click" @update:value="emit('change')" />
    </div>
    <div class="hint err" v-if="hopIssue(0)" style="margin: -4px 0 6px 62px">
      {{ hopIssue(0)?.message }}
    </div>
    <div class="chain-tip" v-if="profile.server.length > 1">
      <span>当前为多跳中转配置（共 {{ profile.server.length }} 跳）</span>
      <n-button size="tiny" text type="info" @click="emit('gotoAdv')">去「高级」编辑 →</n-button>
    </div>
  </div>
</template>

<style scoped>
.chain-tip { margin-top: 10px; padding-top: 10px; border-top: 1px dashed var(--border);
  display: flex; align-items: center; gap: 8px; font-size: 12px; color: var(--text-dim); }
</style>
