<script setup lang="ts">
import { computed } from 'vue'
import { usageFontStyles, type UsageFontSettings } from '../utils/display'

const props = defineProps<{ settings: UsageFontSettings; theme: string }>()
const style = computed(() => usageFontStyles(props.settings))
</script>

<template>
  <div class="usage-font-preview" :data-theme="theme" :style="style">
    <header><span class="usage-font-preview-mark">◫</span><div><strong>模型调用统计</strong><small>Codex 本地日志 · DeepSeek 余额观测</small></div><span>更新于 12:30</span></header>
    <div class="usage-font-preview-card">
      <div class="usage-font-preview-head"><strong>Token 活动</strong><span>每天 · 每周 · 累计总量</span></div>
      <div class="usage-font-preview-heat" aria-hidden="true"><i v-for="level in ['l0', 'l1', 'l2', 'l3', 'l4', 'l2', 'l1', 'l3', 'l0', 'l2', 'l4', 'l1']" :key="level" :class="level" /></div>
      <p><span>近一年 · 本机日</span><span>峰值 1,234,567</span></p>
    </div>
    <p class="usage-font-preview-note">标题、正文与辅助文字会一起应用到热力图、柱状图和可读列表。</p>
  </div>
</template>

<style scoped>
.usage-font-preview { padding: 14px; border: 1px solid var(--surface-line); border-radius: 10px; background: var(--surface-bg); color: var(--surface-text); }
.usage-font-preview header { display: flex; align-items: center; gap: 7px; padding-bottom: 10px; border-bottom: 1px solid var(--surface-line); }
.usage-font-preview-mark { display: grid; place-items: center; width: 22px; height: 22px; border-radius: 6px; color: var(--quota-week); background: var(--surface-selected); font-size: var(--usage-font-body); }
.usage-font-preview header strong { display: block; font-size: var(--usage-font-title); font-weight: 600; line-height: 1.15; }
.usage-font-preview header small { display: block; margin-top: 2px; color: var(--surface-faint); font-size: var(--usage-font-meta); }
.usage-font-preview header > span:last-child { margin-left: auto; color: var(--surface-faint); font-size: var(--usage-font-meta); white-space: nowrap; }
.usage-font-preview-card { margin-top: 12px; padding: 12px; border: 1px solid var(--surface-line); border-radius: 9px; background: var(--surface-inset); }
.usage-font-preview-head { display: flex; align-items: baseline; justify-content: space-between; gap: 8px; }
.usage-font-preview-head strong { font-size: var(--usage-font-title); font-weight: 600; line-height: 1.2; }
.usage-font-preview-head span { color: var(--surface-muted); font-size: var(--usage-font-meta); }
.usage-font-preview-heat { display: grid; grid-template-columns: repeat(12, 1fr); gap: 3px; margin-top: 14px; }
.usage-font-preview-heat i { height: 10px; border-radius: 2px; background: var(--surface-raised); }
.usage-font-preview-heat i.l1 { background: color-mix(in srgb, var(--quota-week) 24%, var(--surface-raised)); }
.usage-font-preview-heat i.l2 { background: color-mix(in srgb, var(--quota-week) 42%, var(--surface-raised)); }
.usage-font-preview-heat i.l3 { background: color-mix(in srgb, var(--quota-week) 63%, var(--surface-raised)); }
.usage-font-preview-heat i.l4 { background: color-mix(in srgb, var(--quota-week) 88%, var(--surface-raised)); }
.usage-font-preview-card p { display: flex; justify-content: space-between; gap: 8px; margin-top: 9px; color: var(--surface-faint); font-size: var(--usage-font-meta); }
.usage-font-preview-note { margin-top: 11px; color: var(--surface-muted); font-size: var(--usage-font-meta); line-height: 1.7; }
</style>
