<script setup lang="ts">
import { computed, ref } from "vue";
import { NButton, NEmpty, NModal, NCard, NSpace, NDropdown, NInput, useMessage, type DropdownOption } from "naive-ui";
import { useProfilesStore } from "../stores/profiles";
import { useRuntimeStore } from "../stores/runtime";
import { useSettingsStore } from "../stores/settings";
import { hasErrors, validateProfile } from "../lib/validate";

const emit = defineEmits<{ import: [] }>();
const profilesStore = useProfilesStore();
const runtimeStore = useRuntimeStore();
const settingsStore = useSettingsStore();
const message = useMessage();

function profileDotClass(id: string) {
  if (runtimeStore.activeProfileId === id) {
    if (runtimeStore.phase === "running") return "green";
    if (runtimeStore.phase === "starting" || runtimeStore.phase === "stopping") return "yellow";
  }
  if (runtimeStore.phase === "failed" && runtimeStore.lastFailedProfileId === id) {
    return "red";
  }
  return "";
}

const latency = computed(() => {
  const r = runtimeStore.lastReport;
  if (r?.l2?.result === "ok") return r.l2.latencyMs;
  return null;
});

const l2FailDetail = computed(() => {
  const l2 = runtimeStore.lastReport?.l2;
  if (!l2 || l2.result === "ok") return "";
  if (l2.result === "local-tcp-fail") return "本地监听端口不可达，点击重试测速";
  if (l2.result === "proxy-handshake-fail") return "代理握手或认证失败，点击重试测速";
  if (l2.result === "timeout") return "隧道探测超时，点击重试测速";
  return `${l2.detail}（点击重试测速）`;
});

function isTestingProfile(id: string) {
  return runtimeStore.testing && runtimeStore.activeProfileId === id;
}
function showLatency(id: string) {
  return !runtimeStore.testing && latency.value !== null && runtimeStore.activeProfileId === id;
}
function showTestFail(id: string) {
  const l2 = runtimeStore.lastReport?.l2;
  return !runtimeStore.testing && !!l2 && l2.result !== "ok" && runtimeStore.activeProfileId === id && runtimeStore.isRunning;
}

const latCls = computed(() => {
  const v = latency.value;
  if (v === null) return "";
  return v < 200 ? "good" : v < 400 ? "mid" : "bad";
});

/** 单击条目:仅切换右侧查看/编辑对象,不中断当前运行的节点 */
function selectProfile(id: string) {
  profilesStore.select(id);
}

/** 双击或右键显式触发:连接或无缝切换到指定配置 */
async function activateProfile(id: string) {
  if (runtimeStore.isBusy) return;
  if (runtimeStore.activeProfileId === id && runtimeStore.isRunning) return;
  profilesStore.select(id);
  const target = profilesStore.profiles.find((p) => p.id === id);
  if (!target) return;

  if (hasErrors(validateProfile(target))) {
    message.error("该配置有误，请先修正后再连接");
    return;
  }
  if (profilesStore.isUnsaved(target.id)) {
    await profilesStore.save({ ...target });
  }
  const r = await runtimeStore.switchTo(target, {
    sysProxyBypass: settingsStore.settings.sysProxyBypass,
    autoSysProxy: settingsStore.settings.setSystemProxyOnConnect,
    onSysProxy: () => settingsStore.refreshSysproxy(),
  });
  if (r.ok) {
    message.success(`已连接「${target.name}」`);
    await runtimeStore.runTest(target.listen);
    await settingsStore.refreshSysproxy();
  } else {
    const msg = r.issues.some((i) => i.severity === "error")
      ? "目标配置校验失败"
      : (runtimeStore.stopReason || "连接失败，详见日志与测速");
    message.error(msg);
  }
}

/* ── 删除:确认弹窗 ── */
const confirmDelId = ref<string | null>(null);
const confirmDelName = computed(() =>
  profilesStore.profiles.find((x) => x.id === confirmDelId.value)?.name ?? "",
);

async function doDelete() {
  const id = confirmDelId.value;
  if (!id) return;
  const name = confirmDelName.value;
  confirmDelId.value = null;
  if (runtimeStore.activeProfileId === id && (runtimeStore.isRunning || runtimeStore.phase === "starting")) {
    await runtimeStore.disconnect(true);
    await settingsStore.refreshSysproxy();
  }
  await profilesStore.remove(id);
  message.success(`已删除「${name}」`);
}

/* ── HTML5 原生拖拽排序 ── */
const dragId = ref<string | null>(null);
const overIndex = ref<number | null>(null);

function onDrop(index: number) {
  if (dragId.value) {
    profilesStore.reorder(dragId.value, index);
  }
  dragId.value = null;
  overIndex.value = null;
}
function onDragEnd() {
  dragId.value = null;
  overIndex.value = null;
}
function onDragOver(index: number) {
  overIndex.value = index;
}
function onDragLeave(index: number) {
  if (overIndex.value === index) overIndex.value = null;
}

/* ── 右键菜单 ── */
const ctxShow = ref(false);
const ctxX = ref(0);
const ctxY = ref(0);
const ctxTargetId = ref<string | null>(null);

const ctxTargetRunning = computed(
  () => runtimeStore.isRunning && runtimeStore.activeProfileId === ctxTargetId.value,
);

const ctxOptions = computed<DropdownOption[]>(() => [
  ...(!ctxTargetRunning.value
    ? [{ label: runtimeStore.isRunning ? "切换到此配置" : "连接此配置", key: "connect", disabled: runtimeStore.isBusy }]
    : []),
  { label: "测试连通性", key: "test", disabled: !ctxTargetRunning.value || runtimeStore.testing },
  { type: "divider", key: "d0" },
  { label: "重命名", key: "rename" },
  { label: "复制档案", key: "duplicate" },
  { type: "divider", key: "d1" },
  { label: "删除", key: "delete" },
]);

function openCtx(e: MouseEvent, id: string) {
  ctxTargetId.value = id;
  ctxX.value = e.clientX;
  ctxY.value = e.clientY;
  ctxShow.value = true;
}
function onCtxSelect(key: string | number) {
  ctxShow.value = false;
  const id = ctxTargetId.value;
  if (!id) return;
  if (key === "connect") void activateProfile(id);
  else if (key === "test") void testConnectivity(id);
  else if (key === "rename") openRename(id);
  else if (key === "duplicate") doDuplicate(id);
  else if (key === "delete") confirmDelId.value = id;
}

/** 端到端连通性测试 */
async function testConnectivity(id: string) {
  if (runtimeStore.testing) return;
  const p = profilesStore.profiles.find((x) => x.id === id);
  if (!p) return;
  if (!runtimeStore.isRunning || runtimeStore.activeProfileId !== id) {
    message.warning("请先连接该配置后再测试");
    return;
  }
  message.info("正在检测连通性…");
  const r = await runtimeStore.runTest(p.listen);
  const l2 = r?.l2;
  if (!l2) return;
  switch (l2.result) {
    case "ok":
      message.success(`✓ 隧道连通 ${l2.latencyMs}ms`);
      break;
    case "local-tcp-fail":
      message.error("✕ 本地端口不可达");
      break;
    case "timeout":
      message.error("✕ 超时(隧道无响应)");
      break;
    case "proxy-handshake-fail":
      message.error("✕ 代理握手失败");
      break;
    case "tunnel-error":
      message.error(`✕ 隧道失败: ${l2.detail}`);
      break;
  }
}

function doDuplicate(id: string) {
  const dup = profilesStore.duplicate(id);
  if (!dup) {
    message.error("复制失败:找不到该档案");
    return;
  }
  profilesStore.select(dup.id);
  message.success(`已复制为「${dup.name}」`);
}

/* ── 重命名 modal ── */
const renameId = ref<string | null>(null);
const renameValue = ref("");
const renameErr = ref("");

function openRename(id: string) {
  const p = profilesStore.profiles.find((x) => x.id === id);
  if (!p) return;
  renameId.value = id;
  renameValue.value = p.name;
  renameErr.value = "";
}

function doRename() {
  const id = renameId.value;
  if (!id) return;
  const next = renameValue.value.trim();
  const r = profilesStore.rename(id, renameValue.value);
  if (!r.ok) {
    renameErr.value = r.message;
    return;
  }
  renameId.value = null;
  renameErr.value = "";
  if (r.changed) message.success(`已重命名为「${next}」`);
}
</script>

<template>
  <aside class="sidebar">
    <div class="sidebar-head">配置档案 <span class="drag-tip">双击连接 · 右键更多</span></div>
    <div class="profile-list">
      <div
        v-for="(p, i) in profilesStore.profiles"
        :key="p.id"
        class="profile-row"
        :class="{ 'drop-before': overIndex === i && dragId !== null && dragId !== p.id }"
        @dragover.prevent="onDragOver(i)"
        @dragleave="onDragLeave(i)"
        @drop.prevent="onDrop(i)"
        @contextmenu.prevent="openCtx($event, p.id)"
      >
        <div
          class="profile"
          :class="{
            active: p.id === profilesStore.currentId,
            dragging: dragId === p.id,
          }"
          draggable="true"
          @dragstart="dragId = p.id"
          @dragend="onDragEnd"
          @click="selectProfile(p.id)"
          @dblclick="activateProfile(p.id)"
        >
          <div class="dot" :class="profileDotClass(p.id)"></div>
          <div class="meta">
            <div class="pname">
              <span class="pname-txt">{{ p.name }}</span>
              <span v-if="profilesStore.isUnsaved(p.id)" class="unsaved" title="有未保存更改">●</span>
            </div>
            <div class="phost">{{ p.server[0]?.host || "未设置服务器" }}</div>
          </div>
          <span v-if="isTestingProfile(p.id)" class="latency testing show">测速中…</span>
          <button
            v-else-if="showTestFail(p.id)"
            type="button"
            class="latency bad show retry-badge"
            :title="l2FailDetail"
            @click.stop="testConnectivity(p.id)"
          >
            重试测速
          </button>
          <span v-else class="latency" :class="[latCls, showLatency(p.id) ? 'show' : '']">{{ latency }} ms</span>
        </div>
      </div>

      <n-empty v-if="profilesStore.profiles.length === 0" description="还没有配置,点下方新建" size="small" style="margin: 24px 0" />
    </div>

    <div class="sidebar-foot">
      <n-button size="small" secondary style="flex: 1" @click="emit('import')">⤓ 导入</n-button>
      <n-button size="small" secondary style="flex: 1" @click="profilesStore.create()">＋ 新建</n-button>
    </div>

    <n-dropdown
      trigger="manual"
      :show="ctxShow"
      :x="ctxX"
      :y="ctxY"
      :options="ctxOptions"
      @select="onCtxSelect"
      @clickoutside="ctxShow = false"
    />

    <n-modal :show="renameId !== null" @update:show="(v: boolean) => { if (!v) { renameId = null; renameErr = ''; } }">
      <n-card title="重命名档案" style="width: 400px" :bordered="false" closable @close="renameId = null">
        <n-input
          v-model:value="renameValue"
          placeholder="配置档案名称"
          :status="renameErr ? 'error' : undefined"
          @keyup.enter="doRename"
        />
        <div class="row-err" v-if="renameErr">{{ renameErr }}</div>
        <template #footer>
          <n-space justify="end">
            <n-button size="small" @click="renameId = null">取消</n-button>
            <n-button size="small" type="primary" @click="doRename">确定</n-button>
          </n-space>
        </template>
      </n-card>
    </n-modal>

    <n-modal :show="confirmDelId !== null" @update:show="(v: boolean) => { if (!v) confirmDelId = null; }">
      <n-card title="删除配置?" style="width: 400px" :bordered="false" closable @close="confirmDelId = null">
        <p class="del-p">「<b>{{ confirmDelName }}</b>」将被删除,此操作不可撤销。</p>
        <template #footer>
          <n-space justify="end">
            <n-button size="small" @click="confirmDelId = null">取消</n-button>
            <n-button size="small" type="error" @click="doDelete">删除</n-button>
          </n-space>
        </template>
      </n-card>
    </n-modal>
  </aside>
</template>

<style scoped>
.sidebar { width: 236px; border-right: 1px solid var(--border); display: flex; flex-direction: column; flex-shrink: 0;
  background: var(--bg); }
.sidebar-head { padding: 12px 14px 6px; font-size: 11px; color: var(--text-faint); letter-spacing: .5px;
  display: flex; justify-content: space-between; align-items: baseline; }
.drag-tip { font-size: 10px; opacity: .7; }
.latency { padding: 1px 8px; border-radius: 10px; font-size: 11px; font-weight: 600;
  visibility: hidden; flex-shrink: 0; border: none; background: transparent; font-family: inherit; }
.latency.show { visibility: visible; }
.latency.good { color: var(--green); background: rgba(24,160,88,.12); }
.latency.mid { color: var(--yellow); background: var(--yellow-bg); }
.latency.bad { color: var(--red); background: rgba(208,48,80,.12); }
.latency.testing { color: var(--text-dim); background: var(--panel2); animation: pulse 1.2s ease-in-out infinite; }
.retry-badge { cursor: pointer; }
.retry-badge:hover { filter: brightness(1.15); }
.profile-list { flex: 1; overflow-y: auto; padding-bottom: 4px; }
.profile-row { position: relative; margin: 2px 8px; }
.profile-row.drop-before::before { content: ''; position: absolute; left: 0; right: 0; top: -3px;
  height: 2px; background: var(--blue); border-radius: 1px; z-index: 1; }
.profile { display: flex; align-items: center; gap: 10px; padding: 9px 12px;
  cursor: grab; border-radius: 7px; border: 1px solid transparent; user-select: none; }
.profile:active { cursor: grabbing; }
.profile:hover { background: var(--panel2); }
.profile.active { background: var(--sidebar-active); border-color: rgba(32,128,240,.4);
  box-shadow: inset 2px 0 0 var(--blue); }
.profile.dragging { opacity: .35; }
.dot { width: 8px; height: 8px; border-radius: 50%; background: var(--text-faint); flex-shrink: 0; }
.dot.green { background: var(--green); box-shadow: 0 0 8px var(--green-glow); }
.dot.yellow { background: var(--yellow); animation: pulse 1.2s ease-in-out infinite; }
.dot.red { background: var(--red); }
@keyframes pulse { 50% { opacity: .35; } }
.meta { flex: 1; min-width: 0; }
.pname { display: flex; align-items: center; gap: 5px; color: var(--text); font-weight: 500; }
.pname-txt { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.unsaved { font-size: 8px; color: var(--yellow); flex-shrink: 0; }
.profile.active .pname { color: var(--blue); font-weight: 600; }
.phost { color: var(--text-dim); font-size: 11px; margin-top: 2px;
  overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-family: Consolas, monospace; }
.del-p { color: var(--text-dim); font-size: 12.5px; line-height: 1.7; }
.del-p b { color: var(--text); }
.row-err { color: var(--red); font-size: 12px; margin-top: 6px; }
.sidebar-foot { margin-top: auto; padding: 10px 14px; display: flex; gap: 8px; border-top: 1px solid var(--border); }
</style>
