<script setup lang="ts">
import type { IslandPage, IslandPageId } from '../types/quota'
import AppIcon from './AppIcon.vue'

defineProps<{ pages: IslandPage[]; activeId: IslandPageId; horizontal?: boolean }>()
defineEmits<{ previous: []; next: []; select: [id: IslandPageId] }>()
</script>

<template>
  <nav v-if="pages.length > 1" class="quota-pagination" :class="{ 'pagination-horizontal': horizontal }" aria-label="模型分页">
    <button class="page-arrow page-previous" aria-label="上一模型" title="上一模型" @click="$emit('previous')"><AppIcon name="chevron" :size="13" /></button>
    <div class="page-dots">
      <button v-for="page in pages" :key="page.id" class="page-dot" :class="{ selected: page.id === activeId }" :aria-label="page.kind === 'quota' ? `查看 ${page.title} 额度` : `查看${page.title}`" :aria-current="page.id === activeId ? 'page' : undefined" @click="$emit('select', page.id)"><span /></button>
    </div>
    <button class="page-arrow page-next" aria-label="下一模型" title="下一模型" @click="$emit('next')"><AppIcon name="chevron" :size="13" /></button>
  </nav>
</template>
