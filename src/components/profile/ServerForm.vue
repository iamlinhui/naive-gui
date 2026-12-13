<script setup lang="ts">
import { computed } from "vue";
import { NInput, NInputNumber, NRadioGroup, NRadioButton } from "naive-ui";
import type { Profile } from "../../lib/schema";
import type { ValidationIssue } from "../../lib/validate";

const props = defineProps<{ profile: Profile; issues: ValidationIssue[] }>();
const emit = defineEmits<{ change: [] }>();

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

// 默认仅展示常用的 HTTPS 与 QUIC;若导入的旧配置使用了 http/socks 则动态补出以防空选中
const schemeOptions = computed(() => {
  const base = [
    { label: "HTTPS (推荐)", value: "https" },
    { label: "QUIC", value: "quic" },
  ];
  const cur = hop.value.scheme;
  if (cur === "http" || cur === "socks") {
    base.push({ label: cur.toUpperCase(), value: cur });
  }
  return base;
});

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
        <n-radio-button v-for="s in schemeOptions" :key="s.value" :value="s.value" :label="s.label" />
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
      ⓘ 当前为导入的多跳代理配置（共 {{ profile.server.length }} 跳），可在下方「高级选项 → 专家参数与原始配置预览」查看完整代理链。
    </div>
  </div>
</template>

<style scoped>
.chain-tip { margin-top: 10px; padding-top: 10px; border-top: 1px dashed var(--border);
  font-size: 12px; color: var(--text-dim); }
</style>
