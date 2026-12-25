<script setup lang="ts">
import { usePreviewStore } from '../stores/preview'
import AppIcon from './AppIcon.vue'

withDefaults(defineProps<{ label?: string }>(), { label: '详情打开方式' })
const store = usePreviewStore()
</script>

<template>
  <div class="detail-trigger-options" role="group" :aria-label="label">
    <button :class="{ selected: store.settings.detailTrigger === 'hover' }" :aria-pressed="store.settings.detailTrigger === 'hover'" @click="store.settings.detailTrigger = 'hover'"><AppIcon name="eye" :size="14" />鼠标悬浮</button>
    <button :class="{ selected: store.settings.detailTrigger === 'click' }" :aria-pressed="store.settings.detailTrigger === 'click'" @click="store.settings.detailTrigger = 'click'"><AppIcon name="mouse" :size="14" />点击打开</button>
  </div>
</template>
