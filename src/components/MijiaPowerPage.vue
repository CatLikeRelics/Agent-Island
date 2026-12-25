<script setup lang="ts">
import { computed } from 'vue'
import { storeToRefs } from 'pinia'
import { mijiaPlug } from '../desktop/bridge'
import { useMijiaPowerStore } from '../stores/mijiaPower'
import AppIcon from './AppIcon.vue'

const { sample, loading, error } = storeToRefs(useMijiaPowerStore())
const clock = new Intl.DateTimeFormat('zh-CN', { timeStyle: 'medium' })
const timeLabel = computed(() => sample.value ? clock.format(new Date(sample.value.sampledAt)) : '')
const switchLabel = computed(() => {
  const isOn = sample.value?.isOn
  if (isOn === true) return '已开启'
  if (isOn === false) return '已关闭'
  return '状态未知'
})
</script>

<template>
  <section class="mijia-power-page" aria-label="插座功率">
    <span class="mijia-power-icon" aria-hidden="true"><AppIcon name="plug" :size="28" /></span>
    <div class="mijia-power-content">
      <div class="mijia-power-heading">
        <h3 :title="mijiaPlug.name">{{ mijiaPlug.name }}</h3>
        <span v-if="sample" class="mijia-switch-state" :class="{ 'is-on': sample.isOn === true }">{{ switchLabel }}</span>
      </div>
      <div v-if="sample" class="mijia-power-reading"><span>当前功率</span><strong>{{ sample.powerW }} <small>W</small></strong></div>
      <p v-if="sample" class="mijia-power-status">更新于 <time :datetime="sample.sampledAt">{{ timeLabel }}</time></p>
      <template v-else>
        <p class="mijia-power-state" role="status">{{ error ? '暂时读不到' : loading ? '正在读取…' : '等待下一次读取' }}</p>
        <p v-if="error" class="mijia-power-status">{{ error }}</p>
      </template>
    </div>
  </section>
</template>

<style scoped>
.mijia-power-page { min-height: 100%; display: flex; align-items: center; justify-content: center; gap: 16px; color: var(--surface-text); }
.mijia-power-icon { flex: none; display: grid; place-items: center; width: 62px; height: 62px; border: 1px solid var(--surface-line); border-radius: 50%; color: var(--accent); background: var(--surface-raised); }
.mijia-power-content { min-width: 0; flex: 1; }
.mijia-power-heading { display: flex; align-items: center; gap: 7px; }
.mijia-power-content h3 { font-size: var(--dock-font-title, 16px); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.mijia-switch-state { flex: none; padding: 2px 6px; border: 1px solid var(--surface-line); border-radius: 10px; color: var(--surface-muted); font-size: var(--dock-font-meta, 11px); }
.mijia-switch-state.is-on { color: var(--accent); background: var(--surface-raised); }
.mijia-power-reading { display: flex; justify-content: space-between; align-items: baseline; flex-wrap: wrap; gap: 4px 10px; margin-top: 8px; font-size: var(--dock-font-body, 13px); }
.mijia-power-reading strong { color: var(--accent); font-size: var(--dock-font-balance, 24px); font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
.mijia-power-reading small { font-size: .6em; }
.mijia-power-state { margin-top: 8px; font-size: var(--dock-font-body, 13px); }
.mijia-power-status { margin-top: 5px; font-size: var(--dock-font-meta, 11px); color: var(--surface-muted); overflow-wrap: anywhere; }
.layout-vertical .mijia-power-page { flex-direction: column; text-align: center; }
.layout-vertical .mijia-power-content { flex: none; width: 100%; }
.layout-vertical .mijia-power-heading { justify-content: center; }
.layout-vertical .mijia-power-reading { flex-direction: column; align-items: center; }
.detail-panel .mijia-power-page { min-height: 145px; padding: 20px var(--panel-padding); }
</style>
