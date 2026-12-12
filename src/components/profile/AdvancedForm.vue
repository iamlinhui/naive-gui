<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { NInputNumber, NInput, NSelect, NButton, NInputGroup } from "naive-ui";
import type { Profile } from "../../lib/schema";
import type { ValidationIssue } from "../../lib/validate";
import { renderConfigJson } from "../../lib/render";

const props = defineProps<{ profile: Profile; issues: ValidationIssue[] }>();
const emit = defineEmits<{ change: [] }>();

const chainOpen = ref(props.profile.server.length > 1);
const listenOpen = ref(false);
const expertOpen = ref(false);

watch(
  () => props.profile.id,
  () => {
    chainOpen.value = props.profile.server.length > 1;
  },
);

const schemeOptions = [
  { label: "https", value: "https" },
  { label: "http", value: "http" },
  { label: "quic", value: "quic" },
  { label: "socks", value: "socks" },
];
const protoOptions = [
  { label: "socks", value: "socks" },
  { label: "http", value: "http" },
];
const addrOptions = [
  { label: "127.0.0.1", value: "127.0.0.1" },
  { label: "0.0.0.0", value: "0.0.0.0" },
  { label: "::1", value: "::1" },
];

function addHop() {
  props.profile.server.push({ scheme: "https", host: "", port: 443 });
  chainOpen.value = true;
  emit("change");
}
function delHop(i: number) {
  if (props.profile.server.length <= 1) return;
  props.profile.server.splice(i, 1);
  emit("change");
}
function moveHop(i: number, dir: -1 | 1) {
  const j = i + dir;
  if (j < 0 || j >= props.profile.server.length) return;
  [props.profile.server[i], props.profile.server[j]] = [props.profile.server[j], props.profile.server[i]];
  emit("change");
}

function addListen() {
  props.profile.listen.push({ proto: "socks", addr: "127.0.0.1", port: 1080 + props.profile.listen.length });
  emit("change");
}
function delListen(i: number) {
  if (props.profile.listen.length <= 1) return;
  props.profile.listen.splice(i, 1);
  emit("change");
}

const hopIssue = (i: number) =>
  props.issues.find((x) => x.kind === "hop" && x.index === i && x.severity === "error");
const listenIssue = (i: number) =>
  props.issues.find((x) => x.kind === "listen" && x.index === i && x.severity === "error");

const previewJson = computed(() => renderConfigJson(props.profile));
</script>

<template>
  <div class="card">
    <div class="card-title">连接调优 <span class="hint" style="margin: 0">一般保持留空即可</span></div>
    <div class="field-row wide">
      <label>并发连接数</label>
      <n-input-number v-model:value="profile.advanced.insecureConcurrency" :min="1" :max="64" placeholder="1"
        size="small" style="width: 140px" :show-button="false" @update:value="emit('change')" />
      <span class="hint" style="margin: 0">默认 1 抗检测最强；网速慢时可尝试填 2</span>
    </div>
    <div class="warnbar y" v-if="(profile.advanced.insecureConcurrency ?? 1) > 1 && (profile.advanced.insecureConcurrency ?? 1) <= 4">
      <i>⚠</i><span>多连接会增加流量特征，建议 ≤ 4（优先尝试 2）。</span>
    </div>
    <div class="warnbar r" v-if="(profile.advanced.insecureConcurrency ?? 1) > 4">
      <i>⛔</i><span>不建议超过 4 个并发连接，易触发流量特征识别。</span>
    </div>
  </div>

  <!-- 折叠 1: 多跳代理链 -->
  <div class="card">
    <div class="adv-head" @click="chainOpen = !chainOpen">
      <span class="chev">{{ chainOpen ? '▾' : '▸' }}</span> 多跳代理链
      <span class="hint" style="margin: 0">需要前置中转代理时展开（当前 {{ profile.server.length }} 跳）</span>
    </div>
    <div v-if="chainOpen" class="adv-body">
      <div v-for="(h, i) in profile.server" :key="i" class="hop" :class="{ 'hop-err': hopIssue(i) }">
        <span class="idx">
          跳 {{ i + 1 }}
          <div v-if="i === profile.server.length - 1" style="font-size: 10px; color: var(--green)">末跳·Naive</div>
          <div v-else style="font-size: 10px; color: var(--text-faint)">前置</div>
        </span>
        <n-input-group style="flex: 1">
          <n-select v-model:value="h.scheme" :options="schemeOptions" size="small" style="width: 96px"
            @update:value="emit('change')" />
          <n-input v-model:value="h.host" placeholder="host" size="small" style="flex: 1"
            @update:value="emit('change')" />
          <n-input-number v-model:value="h.port" :min="1" :max="65535" size="small" style="width: 96px"
            :show-button="false" @update:value="emit('change')" />
        </n-input-group>
        <n-button size="tiny" circle title="上移" :disabled="i === 0" @click="moveHop(i, -1)">↑</n-button>
        <n-button size="tiny" circle title="下移" :disabled="i === profile.server.length - 1" @click="moveHop(i, 1)">↓</n-button>
        <n-button size="tiny" circle type="error" title="删除此跳" v-if="profile.server.length > 1" @click="delHop(i)">✕</n-button>
      </div>
      <n-button size="small" dashed style="margin-top: 10px" @click="addHop">＋ 添加跳点</n-button>
    </div>
  </div>

  <!-- 折叠 2: 自定义监听端点 -->
  <div class="card">
    <div class="adv-head" @click="listenOpen = !listenOpen">
      <span class="chev">{{ listenOpen ? '▾' : '▸' }}</span> 自定义本地监听端点
      <span class="hint" style="margin: 0">管理多端口或 IPv6 (::1) 监听</span>
    </div>
    <div v-if="listenOpen" class="adv-body">
      <div v-for="(l, i) in profile.listen" :key="i" class="lrow" :class="{ 'lrow-err': listenIssue(i) }">
        <n-select v-model:value="l.proto" :options="protoOptions" size="small" style="width: 96px"
          @update:value="emit('change')" />
        <n-select v-model:value="l.addr" :options="addrOptions" size="small" style="width: 124px"
          @update:value="emit('change')" />
        <n-input-number v-model:value="l.port" :min="1" :max="65535" size="small" style="width: 100px"
          :show-button="false" @update:value="emit('change')" />
        <span class="spacer"></span>
        <n-button size="tiny" circle type="error" title="删除" :disabled="profile.listen.length <= 1"
          @click="delListen(i)">✕</n-button>
      </div>
      <n-button size="small" dashed style="margin-top: 6px" @click="addListen">＋ 添加监听端口</n-button>
    </div>
  </div>

  <!-- 折叠 3: 专家参数与 config.json 预览 -->
  <div class="card">
    <div class="adv-head" @click="expertOpen = !expertOpen">
      <span class="chev">{{ expertOpen ? '▾' : '▸' }}</span> 专家参数与原始配置预览
      <span class="hint" style="margin: 0">自定义 HTTP 头、DNS 映射与 config.json</span>
    </div>
    <div v-if="expertOpen" class="adv-body">
      <div class="field-row wide">
        <label>extra-headers</label>
        <n-input v-model:value="profile.advanced.extraHeaders" placeholder="X-Header: value" size="small"
          style="flex: 1" @update:value="(v: string) => { profile.advanced.extraHeaders = v || undefined; emit('change'); }" />
      </div>
      <div class="field-row wide">
        <label>host-resolver-rules</label>
        <n-input v-model:value="profile.advanced.hostResolverRules" placeholder="MAP a.example 1.2.3.4" size="small"
          style="flex: 1" @update:value="(v: string) => { profile.advanced.hostResolverRules = v || undefined; emit('change'); }" />
      </div>
      <div class="prev">{{ previewJson }}</div>
    </div>
  </div>
</template>

<style scoped>
.adv-head { display: flex; align-items: center; gap: 8px; cursor: pointer; color: var(--text);
  font-size: 13.5px; font-weight: 600; padding: 2px 0; user-select: none; letter-spacing: .2px; }
.adv-head .chev { color: var(--text-dim); font-size: 12px; width: 12px; flex-shrink: 0; }
.adv-head:hover .chev { color: var(--blue); }
.adv-body { padding-top: 12px; }
.hop { display: flex; align-items: center; gap: 8px; padding: 8px 0; border-bottom: 1px dashed var(--border); }
.hop:last-of-type { border-bottom: none; }
.hop .idx { width: 52px; font-size: 11px; color: var(--text-faint); flex-shrink: 0; }
.hop-err { border-left: 2px solid var(--red); padding-left: 8px; border-radius: 2px; }
.lrow { display: flex; align-items: center; gap: 8px; margin-bottom: 8px; }
.lrow-err { border-left: 2px solid var(--red); padding-left: 8px; border-radius: 2px; }
.prev { background: var(--panel); border: 1px solid var(--border); border-radius: 6px;
  padding: 10px 12px; margin-top: 12px; font-size: 12px; line-height: 1.85;
  font-family: "Cascadia Code", Consolas, monospace; white-space: pre-wrap; word-break: break-all;
  color: var(--text-dim); max-height: 280px; overflow-y: auto; user-select: text; }
i { font-style: normal; flex-shrink: 0; }
</style>
