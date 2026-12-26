<script setup lang="ts">
import { defineAsyncComponent, ref } from 'vue'
import { useMemoStore } from '../stores/memos'
import MailOverlay from './MailOverlay.vue'

const MemoLibrary = defineAsyncComponent(() => import('./MemoLibrary.vue'))
const memos = useMemoStore()
const library = ref<InstanceType<typeof MemoLibrary>>()
</script>

<template>
  <MailOverlay :open="memos.previewOpen" label="备忘录" variant="memo-preview-dialog" @close="library?.requestClose()">
    <MemoLibrary ref="library" :initial-id="memos.previewSelection" @close="memos.previewOpen = false" />
  </MailOverlay>
</template>
