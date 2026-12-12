<script setup lang="ts">
/**
 * 校验问题汇总(去除了技术错误码前缀,用直观图标与自然语言展示)。
 */
import type { ValidationIssue } from "../lib/validate";

defineProps<{ issues: ValidationIssue[] }>();

function icon(sev: ValidationIssue["severity"]) {
  if (sev === "error") return "✕";
  if (sev === "warning") return "⚠";
  return "ℹ";
}
</script>

<template>
  <div v-if="issues.length" class="issues">
    <div v-for="(i, idx) in issues" :key="idx" class="issue" :class="i.severity">
      <span class="iicon">{{ icon(i.severity) }}</span>
      <span>{{ i.message }}</span>
    </div>
  </div>
</template>

<style scoped>
.issues { margin-top: 18px; padding-top: 14px; border-top: 1px solid var(--border);
  display: flex; flex-direction: column; gap: 6px; }
.issue { font-size: 12px; display: flex; gap: 7px; align-items: baseline; }
.issue.error { color: var(--red); }
.issue.warning { color: var(--yellow); }
.issue.info { color: var(--text-dim); }
.iicon { flex-shrink: 0; font-size: 11px; }
</style>
