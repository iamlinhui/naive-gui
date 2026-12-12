<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { NButton, NTabs, NTabPane, useMessage } from "naive-ui";
import { useProfilesStore } from "../stores/profiles";
import { useRuntimeStore } from "../stores/runtime";
import { hasErrors, validateProfile } from "../lib/validate";
import IssueList from "./IssueList.vue";
import ServerForm from "./profile/ServerForm.vue";
import ListenEditor from "./profile/ListenEditor.vue";
import AdvancedForm from "./profile/AdvancedForm.vue";
import DebugForm from "./profile/DebugForm.vue";

const profilesStore = useProfilesStore();
const runtimeStore = useRuntimeStore();
const message = useMessage();

const tab = ref<string>("basic");
const profile = computed(() => profilesStore.current!);

const issues = computed(() => (profile.value ? validateProfile(profile.value) : []));
const readOnly = computed(() => !runtimeStore.canEdit);

const basicIssues = computed(() =>
  issues.value.filter((i) => i.kind === "hop" || i.kind === "listen" || i.kind === "profile"),
);
const advIssues = computed(() =>
  issues.value.filter((i) => i.kind === "advanced" || i.kind === "chain"),
);
const diagIssues = computed(() =>
  issues.value.filter((i) => i.kind === "debug"),
);

const tabErrs = computed<Record<string, number>>(() => {
  const map: Record<string, number> = { basic: 0, adv: 0, diag: 0 };
  for (const i of issues.value) {
    if (i.severity !== "error") continue;
    const key = i.kind === "advanced" || i.kind === "chain" ? "adv"
      : i.kind === "debug" ? "diag" : "basic";
    map[key] = (map[key] ?? 0) + 1;
  }
  return map;
});

/** 新建且未填 host → 显示轻量新手引导 */
const isNewcomer = computed(() => profile.value?.server[0]?.host?.trim() === "");

async function save() {
  if (!profile.value) return;
  if (hasErrors(issues.value)) {
    message.error("请先修正配置中的错误后再保存");
    return;
  }
  await profilesStore.save({ ...profile.value });
  message.success("配置已保存");
}

function onKeyDown(e: KeyboardEvent) {
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
    e.preventDefault();
    if (profilesStore.isDirty && !readOnly.value) {
      void save();
    }
  }
}

onMounted(() => window.addEventListener("keydown", onKeyDown));
onUnmounted(() => window.removeEventListener("keydown", onKeyDown));
</script>

<template>
  <section class="detail">
    <n-tabs v-model:value="tab" type="line" size="small" :animated="false"
            class="detail-tabs" pane-style="padding:0">
      <template #suffix>
        <n-button size="tiny" :type="profilesStore.isDirty ? 'primary' : 'default'"
          :disabled="!profilesStore.isDirty || readOnly" @click="save">
          {{ profilesStore.isDirty ? "● 保存" : "已保存" }}
        </n-button>
      </template>

      <n-tab-pane name="basic">
        <template #tab>基本配置<span v-if="tabErrs.basic" class="verr">({{ tabErrs.basic }})</span></template>
        <div :class="{ ro: readOnly }">
          <div class="note-readonly" v-if="readOnly">🔒 运行中 — 配置已锁定，断开后可修改</div>
          <div class="warnbar y" v-if="profile.routingMode === 'multi'">
            <i>ℹ</i>
            <span>
              当前为导入的多代理链配置（共 {{ profile.chains?.length ?? 0 }} 条链），可在「高级」页查看完整配置。
            </span>
          </div>
          <div v-if="isNewcomer" class="guide-card">
            <span class="guide-ico">🚀</span>
            <span class="guide-txt">
              只需填写服务器<b>地址</b>和<b>账号密码</b>，然后点击右下角 <b>▶ 连接</b> 即可上网；只有分享链接？点左下角 <b>⤓ 导入</b> 一键填入。
            </span>
          </div>
          <ServerForm :profile="profile" :issues="issues" @change="profilesStore.markDirty()" @goto-adv="tab = 'adv'" />
          <ListenEditor :profile="profile" :issues="issues" @change="profilesStore.markDirty()" @goto-adv="tab = 'adv'" />
          <IssueList :issues="basicIssues" />
        </div>
      </n-tab-pane>

      <n-tab-pane name="diag">
        <template #tab>日志与测速<span v-if="tabErrs.diag" class="verr">({{ tabErrs.diag }})</span></template>
        <DebugForm :profile="profile" :issues="issues" @change="profilesStore.markDirty()" />
        <IssueList :issues="diagIssues" />
      </n-tab-pane>

      <n-tab-pane name="adv">
        <template #tab>高级<span v-if="tabErrs.adv" class="verr">({{ tabErrs.adv }})</span></template>
        <div :class="{ ro: readOnly }">
          <div class="note-readonly" v-if="readOnly">🔒 运行中 — 配置已锁定，断开后可修改</div>
          <AdvancedForm :profile="profile" :issues="issues" @change="profilesStore.markDirty()" />
          <IssueList :issues="advIssues" />
        </div>
      </n-tab-pane>
    </n-tabs>
  </section>
</template>

<style scoped>
.detail { flex: 1; display: flex; flex-direction: column; min-width: 0; min-height: 0; }
.detail-tabs { flex: 1; min-height: 0; display: flex; flex-direction: column; }
.detail-tabs :deep(.n-tabs-nav) { padding: 0 16px; flex-shrink: 0; }
.detail-tabs :deep(.n-tabs-pane-wrapper) { flex: 1; min-height: 0; overflow-y: auto; }
.detail-tabs :deep(.n-tab-pane) { flex: 1; min-height: 0; overflow-y: auto; padding: 16px 20px !important; }

.ro { opacity: .5; pointer-events: none; }
.ro .note-readonly { pointer-events: none; }
.verr { color: var(--red); margin-left: 3px; font-size: 11px; }

.note-readonly { display: flex; align-items: center; gap: 8px; margin-bottom: 14px; padding: 8px 12px;
  background: var(--panel2); border: 1px dashed var(--border); border-radius: var(--radius);
  color: var(--text-dim); font-size: 12px; }
.guide-card { display: flex; align-items: flex-start; gap: 10px;
  background: linear-gradient(135deg, rgba(32,128,240,.10), rgba(24,160,88,.08));
  border: 1px solid rgba(32,128,240,.32); border-radius: 9px; padding: 11px 14px; margin-bottom: 16px;
  font-size: 12.5px; line-height: 1.65; color: var(--text-dim); }
.guide-ico { font-size: 15px; line-height: 1.4; flex-shrink: 0; }
.guide-txt b { color: var(--text); }
</style>
