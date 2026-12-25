<script setup lang="ts">
import { ref } from 'vue'
import { errorText, invoke, isDesktop } from '../desktop/bridge'
import AppIcon from './AppIcon.vue'

const opening = ref(false)
const error = ref('')

async function open() {
  if (opening.value) return
  opening.value = true
  error.value = ''
  try {
    await invoke('peripherals_open')
  } catch (failure) {
    error.value = errorText(failure)
  } finally {
    opening.value = false
  }
}
</script>

<template>
  <button v-if="isDesktop" class="icon-button" type="button" title="外设电量" aria-label="打开外设电量窗口" :disabled="opening" @click="open">
    <AppIcon name="mouse" :size="15" />
  </button>
  <span v-if="error" class="peripheral-open-error" role="status">{{ error }}</span>
</template>

<style scoped>
.peripheral-open-error { position: absolute; inset-inline: 8px; top: 38px; z-index: 1; padding: 6px 8px; border-radius: 6px; background: var(--page-bg); color: var(--color-danger); }
</style>
