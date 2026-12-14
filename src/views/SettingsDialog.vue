<script setup lang="ts">
import { computed, reactive, ref } from "vue";
import {
  NModal, NCard, NInput, NButton, NSwitch, NRadioGroup, NRadioButton,
  NSelect, NForm, NFormItem, NAlert, NSpace, useMessage,
} from "naive-ui";
import { useSettingsStore } from "../stores/settings";
import { useProfilesStore } from "../stores/profiles";
import { useUpdaterStore } from "../stores/updater";
import { api, type AppSettings } from "../lib/ipc";

const emit = defineEmits<{ close: [] }>();
const settingsStore = useSettingsStore();
const profilesStore = useProfilesStore();
const updaterStore = useUpdaterStore();
const message = useMessage();

const draft = reactive<AppSettings>({ ...settingsStore.settings });

const browsePath = ref(draft.naiveBinaryPath ?? "");
const detecting = ref(false);
const saving = ref(false);
const checkedThisOpen = ref(false);
const detectResult = ref<{ ok: boolean; version?: string; error?: string } | null>(null);
// 仅当未检测到内核时默认展开高级设置;平时折叠保持界面简洁
const showAdvanced = ref(!settingsStore.naiveBinarySource);

// UWP 回环豁免修复仅 Windows 需要(设置入口按平台显隐)
const isWindows = /windows/i.test(navigator.userAgent);
const uwpFixing = ref(false);

async function fixUwp() {
  uwpFixing.value = true;
  try {
    const r = await api.fixUwpLoopback();
    message.success(`已豁免 ${r.packages} 个 UWP 应用的回环限制,Store 等应用现在可走本机代理`);
  } catch (e) {
    const err = e as { message?: string } | string;
    message.error(typeof err === "string" ? err : (err?.message ?? "UWP 修复失败"));
  } finally {
    uwpFixing.value = false;
  }
}

const themeOptions = [
  { label: "跟随系统", value: "auto" },
  { label: "暗色", value: "dark" },
  { label: "亮色", value: "light" },
];

const autoConnectOptions = computed(() => [
  { label: "不自动连接", value: "" },
  ...profilesStore.profiles.map((p) => ({ label: p.name, value: p.id })),
]);

const autoConnectValue = computed({
  get: () => draft.autoConnectProfileId ?? "",
  set: (v: string) => {
    draft.autoConnectProfileId = v || null;
  },
});

async function pickBinary() {
  try {
    const picked = await api.pickNaiveBinary();
    if (picked) {
      browsePath.value = picked;
      await detect();
    }
  } catch (e) {
    message.error(String(e));
  }
}

async function detect() {
  if (!browsePath.value) return;
  detecting.value = true;
  detectResult.value = await settingsStore.detect(browsePath.value);
  if (detectResult.value?.ok) {
    draft.naiveBinaryPath = browsePath.value;
  }
  detecting.value = false;
}

async function openDataDir() {
  try {
    await api.openDataDir();
  } catch (e) {
    message.error(String(e));
  }
}

async function checkUpdateNow() {
  const res = await updaterStore.check(false);
  checkedThisOpen.value = true;
  if (res?.hasUpdate) {
    updaterStore.openDialog();
    emit("close");
  }
}

function openUpdateModal() {
  updaterStore.openDialog();
  emit("close");
}

const binLine = computed(() => {
  if (settingsStore.naiveBinarySource === "bundled") {
    return settingsStore.naiveVersion
      ? `✓ 内核 v${settingsStore.naiveVersion} (程序自带)`
      : "✓ 程序自带内核";
  }
  if (settingsStore.naiveBinarySource === "explicit") {
    return `✓ 内核: ${settingsStore.naiveBinary}`;
  }
  return "⚠ 未找到内核，请将内核放到程序目录或在上方选择";
});

const dataLine = computed(() => {
  const d = settingsStore.dataDir;
  if (!d) return "";
  return `数据目录: ${d.path}${d.portable ? " (便携模式)" : ""}`;
});

async function save() {
  saving.value = true;
  try {
    draft.naiveBinaryPath = browsePath.value.trim() || null;
    const prev = { ...settingsStore.settings };
    Object.assign(settingsStore.settings, draft);
    try {
      await settingsStore.persist();
    } catch (e) {
      Object.assign(settingsStore.settings, prev);
      const err = e as { message?: string } | string;
      message.error(typeof err === "string" ? err : (err?.message ?? "保存设置失败"));
      return;
    }
    await settingsStore.refreshNaiveBinary();
    message.success("设置已保存");
    emit("close");
  } finally {
    saving.value = false;
  }
}
</script>

<template>
  <n-modal :show="true" @update:show="(v: boolean) => { if (!v) emit('close'); }">
    <n-card title="设置" style="width: 560px" :bordered="false" closable @close="emit('close')">
      <n-form label-placement="left" label-width="148">
        <n-form-item label="界面主题">
          <n-radio-group v-model:value="draft.theme" size="small">
            <n-radio-button v-for="o in themeOptions" :key="o.value" :value="o.value" :label="o.label" />
          </n-radio-group>
        </n-form-item>

        <n-form-item label="连接后自动开启系统代理">
          <n-switch v-model:value="draft.setSystemProxyOnConnect" />
          <span class="hint">开启后浏览器等应用自动走代理</span>
        </n-form-item>

        <n-form-item label="关闭窗口时最小化到托盘">
          <n-switch v-model:value="draft.minimizeToTray" />
          <span class="hint">关闭后程序在后台继续运行</span>
        </n-form-item>

        <n-form-item label="开机自动启动">
          <n-switch v-model:value="draft.autoStartApp" />
        </n-form-item>

        <n-form-item label="启动后自动连接">
          <n-select v-model:value="autoConnectValue" :options="autoConnectOptions" size="small" />
        </n-form-item>

        <n-form-item label="软件版本">
          <n-space align="center" :size="10">
            <span class="ver-txt">v{{ updaterStore.currentVersion }}</span>
            <n-button size="small" :loading="updaterStore.checking" @click="checkUpdateNow">检查更新</n-button>
            <n-button
              v-if="updaterStore.info?.hasUpdate"
              size="tiny"
              type="primary"
              secondary
              @click="openUpdateModal"
            >
              发现新版本 v{{ updaterStore.info.latestVersion }}
            </n-button>
            <span
              v-else-if="checkedThisOpen && updaterStore.info && !updaterStore.info.hasUpdate"
              class="ver-ok"
            >
              ✓ 已是最新版本
            </span>
            <span v-else-if="updaterStore.error" class="ver-err">{{ updaterStore.error }}</span>
          </n-space>
        </n-form-item>

        <div class="adv-toggle" @click="showAdvanced = !showAdvanced">
          <span class="chev">{{ showAdvanced ? '▾' : '▸' }}</span>
          <span>高级设置（内核路径 / 忽略地址 / {{ isWindows ? 'UWP 修复 / ' : '' }}数据目录）</span>
        </div>

        <div v-if="showAdvanced" class="adv-box">
          <n-form-item label="naive 内核路径">
            <n-space :wrap="false" style="width: 100%">
              <n-input v-model:value="browsePath" placeholder="留空 = 自动使用自带内核" style="flex: 1" />
              <n-button @click="pickBinary">浏览…</n-button>
              <n-button :loading="detecting" @click="detect">检测</n-button>
            </n-space>
          </n-form-item>

          <n-form-item :show-label="false">
            <n-alert :type="settingsStore.naiveBinarySource ? 'success' : 'warning'" style="width: 100%">
              <div class="alert-row">
                <div class="alert-lines">
                  <div>{{ binLine }}</div>
                  <div v-if="dataLine" class="data-line">{{ dataLine }}</div>
                </div>
                <n-button size="tiny" quaternary @click="openDataDir">打开目录</n-button>
              </div>
            </n-alert>
          </n-form-item>

          <n-form-item v-if="detectResult && detectResult.ok !== true" :show-label="false">
            <n-alert type="error" style="width: 100%">{{ detectResult.error }}</n-alert>
          </n-form-item>
          <n-form-item v-if="detectResult?.ok" :show-label="false">
            <n-alert type="success" style="width: 100%">
              检测到内核 v{{ detectResult.version }}
            </n-alert>
          </n-form-item>

          <n-form-item label="系统代理忽略地址" :style="isWindows ? '' : 'margin-bottom: 0'">
            <n-input v-model:value="draft.sysProxyBypass" type="textarea" :autosize="{ minRows: 2, maxRows: 4 }"
              placeholder="localhost;127.*;10.*;172.16.*-172.31.*;192.168.*;<local>"
              style="font-family: Consolas, monospace" />
          </n-form-item>

          <n-form-item v-if="isWindows" label="UWP 应用联网" style="margin-bottom: 0">
            <n-space align="center" :size="10">
              <n-button size="small" :loading="uwpFixing" @click="fixUwp">修复 Store 等应用</n-button>
              <span class="hint" style="margin-left: 0">开启系统代理后 Store/邮件等打不开时点一次,UAC 授权后永久生效</span>
            </n-space>
          </n-form-item>
        </div>
      </n-form>

      <template #footer>
        <n-space justify="end">
          <n-button @click="emit('close')">取消</n-button>
          <n-button type="primary" :loading="saving" @click="save">保存设置</n-button>
        </n-space>
      </template>
    </n-card>
  </n-modal>
</template>

<style scoped>
.hint { font-size: 12px; color: var(--text-faint); margin-left: 12px; }
.adv-toggle { display: flex; align-items: center; gap: 6px; padding: 8px 0 4px;
  cursor: pointer; color: var(--text-dim); font-size: 12.5px; font-weight: 500; user-select: none;
  border-top: 1px solid var(--border); margin-top: 4px; }
.adv-toggle:hover { color: var(--text); }
.adv-toggle .chev { width: 12px; font-size: 11px; }
.adv-box { padding-top: 12px; }
.alert-row { display: flex; align-items: center; justify-content: space-between; gap: 10px; }
.alert-lines { min-width: 0; font-size: 12px; }
.data-line { color: var(--text-dim); margin-top: 2px; word-break: break-all; }
.ver-txt { font-size: 13px; color: var(--text); font-weight: 500; }
.ver-ok { font-size: 12px; color: var(--green); }
.ver-err { font-size: 12px; color: var(--red); }
</style>
