<script setup lang="ts">
import { computed } from 'vue'
import { normalizePercent, percentText } from '../utils/quota'

const props = withDefaults(defineProps<{ week: number | null; fiveHour?: number | null; compact?: boolean; status?: string }>(), { compact: false, status: 'ready' })
const centerValue = computed(() => props.fiveHour === undefined ? props.week : props.fiveHour)
const rings = computed(() => [
  { radius: 48, value: normalizePercent(props.week), name: 'week' },
  ...(props.fiveHour === undefined ? [] : [{ radius: 36, value: normalizePercent(props.fiveHour), name: 'five-hour' }]),
])
const label = computed(() => `周额度剩余 ${percentText(props.week)}${props.fiveHour !== undefined ? `，5 小时额度剩余 ${percentText(props.fiveHour)}` : ''}`)
</script>

<template>
  <svg class="quota-ring" :class="{ compact, 'is-refreshing': status === 'refreshing' }" viewBox="0 0 120 120" role="img" :aria-label="label">
    <g v-for="ring in rings" :key="ring.name" transform="rotate(-90 60 60)">
      <circle class="ring-track" cx="60" cy="60" :r="ring.radius" fill="none" :stroke-width="compact ? 9 : 6" />
      <circle v-if="ring.value !== null" :class="['ring-progress', `ring-${ring.name}`]" cx="60" cy="60" :r="ring.radius" fill="none" :stroke-width="compact ? 9 : 6" stroke-linecap="round"
        :stroke-dasharray="2 * Math.PI * ring.radius" :stroke-dashoffset="2 * Math.PI * ring.radius * (1 - ring.value / 100)" />
    </g>
    <slot v-if="!compact && $slots.center" name="center" />
    <template v-else-if="!compact">
      <text class="ring-center-value" x="60" y="62" text-anchor="middle">{{ percentText(centerValue) }}</text>
      <text class="ring-center-label" x="60" y="78" text-anchor="middle">{{ fiveHour === undefined ? '周额度剩余' : '5 小时剩余' }}</text>
    </template>
  </svg>
</template>
