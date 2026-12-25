<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { MailMessage } from '../types/mail'
import { mailHtmlDocument } from '../utils/mailHtml'
import { usePreviewStore } from '../stores/preview'
import { mailContentScale } from '../utils/display'
import { mailTextParts, mailWebUrl } from '../utils/mailLinks'
import bridgeCode from '../utils/mailLinkBridge.js?raw'
import { errorText, invoke, isDesktop } from '../desktop/bridge'

const props = defineProps<{ message: MailMessage }>()
const preview = usePreviewStore()
const remoteImages = ref(true)
const reloadVersion = ref(0)
const frame = ref<HTMLIFrameElement>()
const linkChannel = ref(crypto.randomUUID()), linkError = ref('')
const formatted = computed(() => props.message.html ? mailHtmlDocument(props.message, remoteImages.value, mailContentScale(preview.settings.display), { code: bridgeCode, channel: linkChannel.value, parentOrigin: window.location.origin }) : undefined)
const textParts = computed(() => mailTextParts(props.message.text))
watch(() => props.message.id, () => { remoteImages.value = true; reloadVersion.value = 0; linkChannel.value = crypto.randomUUID(); linkError.value = '' })
function reloadImages() { remoteImages.value = true; reloadVersion.value++ }
async function openLink(value: string) {
  const url = mailWebUrl(value)
  if (!url) return
  linkError.value = ''
  try {
    if (isDesktop) await invoke('open_mail_link', { url })
    else window.open(url, '_blank', 'noopener,noreferrer')
  } catch (error) { linkError.value = errorText(error) }
}
function receiveLink(event: MessageEvent) {
  const data = event.data
  if (event.source !== frame.value?.contentWindow || event.origin !== 'null' || !data || data.type !== 'agent-island:mail-link' || data.channel !== linkChannel.value || typeof data.url !== 'string') return
  void openLink(data.url)
}
onMounted(() => window.addEventListener('message', receiveLink))
onBeforeUnmount(() => window.removeEventListener('message', receiveLink))
</script>

<template>
  <div v-if="formatted" class="mail-html-body">
    <div class="mail-format-toolbar"><span>原邮件格式</span><button v-if="formatted.hasRemoteImages" title="默认自动加载外部图片，点击可重试" @click="reloadImages">重新加载图片</button></div>
    <iframe ref="frame" class="mail-html-frame" title="原邮件正文" sandbox="allow-scripts" referrerpolicy="no-referrer" :srcdoc="`${formatted.source}<!-- reload:${reloadVersion} -->`" />
  </div>
  <div v-else class="mail-message-text"><template v-for="(part, index) in textParts" :key="index"><a v-if="part.url" :href="part.url" target="_blank" rel="noopener noreferrer" @click.prevent="openLink(part.url)" @auxclick.middle.prevent="openLink(part.url)">{{ part.text }}</a><template v-else>{{ part.text }}</template></template></div>
  <p v-if="linkError" class="mail-link-error" role="status">{{ linkError }}</p>
</template>
