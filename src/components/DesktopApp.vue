<script setup lang="ts">
import { ref } from 'vue'
import FloatingPill from './FloatingPill.vue'
import DockedQuotaPanel from './DockedQuotaPanel.vue'
import QuotaDetailPanel from './QuotaDetailPanel.vue'
import MailReader from './MailReader.vue'
import MailAccountSettings from './MailAccountSettings.vue'
import BackupDialog from './BackupDialog.vue'
import { useNativeIsland } from '../desktop/useNativeIsland'
import { useMijiaPowerStore } from '../stores/mijiaPower'
import { invoke } from '../desktop/bridge'

const stage = ref<HTMLElement>(), host = ref<HTMLElement>(), detail = ref<HTMLElement>()
useMijiaPowerStore()
const { store, modalOpen, layout, position, expanded, floatingVisible, floatingClosing, dragging, motion, interaction, startPointer, activateKeyboard, screen } = useNativeIsland(stage, host, detail)
</script>

<template>
  <main ref="stage" class="native-island" :data-theme="store.settings.theme" :style="{ '--panel-opacity': store.settings.opacity / 100, '--dock-max-width': screen.area.width / screen.scale - 24 + 'px', '--dock-max-height': screen.area.height / screen.scale - 24 + 'px' }" @contextmenu.prevent="invoke('native_context_menu').catch(() => {})">
    <div v-show="!modalOpen" ref="host" class="pill-positioner" :style="{ left: position.x + 'px', top: position.y + 'px' }">
      <FloatingPill v-show="!expanded && !motion.isAnimating.value" :dragging="dragging" @pointerdown="event => startPointer(event)" @activate="activateKeyboard" />
      <Transition :css="false" @enter="motion.enter" @leave="motion.leave" @after-leave="motion.cancel" @enter-cancelled="motion.cancel" @leave-cancelled="motion.cancel"><DockedQuotaPanel v-if="expanded && store.dockEdge !== 'none'" :edge="store.dockEdge" @dragstart="event => startPointer(event, 'expanded')" @close="interaction.close" /></Transition>
    </div>
    <Transition name="detail-reveal" @before-leave="floatingClosing = true" @after-leave="floatingClosing = false" @leave-cancelled="floatingClosing = false"><div v-show="floatingVisible && !modalOpen" ref="detail" class="detail-positioner" :class="{ 'is-settings-layer': store.settingsOpen }" :style="{ left: layout.detail.x + 'px', top: layout.detail.y + 'px', width: layout.detail.width + 'px', '--detail-max-height': layout.maxDetailHeight + 'px' }"><QuotaDetailPanel /></div></Transition>
  </main>
  <MailReader /><MailAccountSettings /><BackupDialog />
</template>
