<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { usePreviewStore } from '../stores/preview'
import { defaultDisplaySettings, defaultDockFontSettings, defaultUsageFontSettings, FONT_PRESETS, MAIL_WINDOW_PRESETS, normalizeDisplaySettings, USAGE_FONT_PRESETS } from '../utils/display'
import type { DockEdge, ProviderId } from '../types/quota'
import { errorText } from '../desktop/bridge'
import MailOverlay from './MailOverlay.vue'
import AppIcon from './AppIcon.vue'
import DisplaySettingsPreview from './DisplaySettingsPreview.vue'
import DockFontPreview from './DockFontPreview.vue'
import UsageFontPreview from './UsageFontPreview.vue'

const store = usePreviewStore()
const draft = ref(defaultDisplaySettings()), tab = ref<'quota' | 'mail'>('quota'), saving = ref(false), feedback = ref('')
const fields = [{ key: 'titleSize', label: '标题', min: 12, max: 24 }, { key: 'bodySize', label: '正文', min: 10, max: 20 }, { key: 'metaSize', label: '辅助文字', min: 9, max: 16 }] as const
const dockFields = [{ key: 'titleSize', label: '标题', min: 12, max: 22 }, { key: 'bodySize', label: '正文', min: 10, max: 18 }, { key: 'metaSize', label: '辅助文字', min: 8, max: 14 }, { key: 'valueSize', label: '额度数字', min: 14, max: 26 }, { key: 'balanceSize', label: '余额金额', min: 20, max: 36 }] as const
const usageFields = [{ key: 'titleSize', label: '标题', min: 12, max: 26 }, { key: 'bodySize', label: '正文', min: 10, max: 22 }, { key: 'metaSize', label: '辅助文字', min: 9, max: 18 }] as const
const isDock = computed(() => store.displayEditorScope === 'dock')
const isUsage = computed(() => store.displayEditorScope === 'usage')
const editorTitle = computed(() => isUsage.value ? '统计窗口字号' : isDock.value ? '吸附面板字体' : '字体与邮件窗口')
const editorSubtitle = computed(() => isUsage.value ? '热力图、柱状图与可读列表独立调整' : isDock.value ? '顶部与左右吸附布局独立调整' : '调整字号与阅读空间')
const fonts = computed(() => isUsage.value ? draft.value.usage : isDock.value ? draft.value.dock : draft.value)
const activeFields = computed(() => isUsage.value ? usageFields : isDock.value ? dockFields : fields)
const presets = computed(() => isUsage.value ? USAGE_FONT_PRESETS : FONT_PRESETS)
const selectedPreset = computed(() => presets.value.find(preset => preset.scale === fonts.value.scale))
const scaleMin = computed(() => isUsage.value ? 80 : 100)
const scaleMax = computed(() => isUsage.value ? 160 : 130)
const scaleTicks = computed(() => presets.value.map(({ scale }) => ({
  scale,
  position: `${100 * (scale - scaleMin.value) / (scaleMax.value - scaleMin.value)}%`,
})))
const scopeHint = computed(() => isUsage.value
  ? '仅调整独立的模型调用统计窗口；标题、统计卡片、热力图标签与说明会同步缩放。邮件和吸附面板字号保持不变。'
  : isDock.value ? '仅调整吸附展开面板，顶部与左右共用。自由悬浮详情和收起胶囊保持原样。' : '实时预览，胶囊尺寸保持不变。整体缩放叠加到字号，并同步调整邮件阅读比例。')
const dockEdge = ref<Exclude<DockEdge, 'none'>>('top'), dockProvider = ref<ProviderId | 'mail'>('codex')
const dockLayouts = [{ edge: 'top', title: '顶部横向' }, { edge: 'left', title: '左侧竖向' }, { edge: 'right', title: '右侧竖向' }] as const
watch(() => store.displayEditorOpen, open => { if (open) { draft.value = normalizeDisplaySettings(store.settings.display); tab.value = 'quota'; dockEdge.value = 'top'; dockProvider.value = 'codex'; feedback.value = '' } })
function close() { if (!saving.value) store.displayEditorOpen = false }
type FontKey = 'titleSize' | 'bodySize' | 'metaSize' | 'valueSize' | 'balanceSize'
type BaseFontKey = 'titleSize' | 'bodySize' | 'metaSize'
function fieldValue(key: FontKey) {
  if (isUsage.value) return draft.value.usage[key as BaseFontKey]
  if (isDock.value || key === 'valueSize' || key === 'balanceSize') return draft.value.dock[key as FontKey]
  return draft.value[key as BaseFontKey]
}
function setField(key: FontKey, value: number) {
  if (isUsage.value) draft.value.usage[key as BaseFontKey] = value
  else if (isDock.value || key === 'valueSize' || key === 'balanceSize') draft.value.dock[key as FontKey] = value
  else draft.value[key as BaseFontKey] = value
}
function updateField(key: FontKey, event: Event) { const input = event.target as HTMLInputElement; if (input.value !== '' && Number.isFinite(input.valueAsNumber)) setField(key, input.valueAsNumber) }
function step(key: FontKey, amount: number) { setField(key, fieldValue(key) + amount); draft.value = normalizeDisplaySettings(draft.value) }
async function save() {
  saving.value = true; feedback.value = ''
  try { await store.saveDisplaySettings(draft.value) } catch (error) { feedback.value = errorText(error) }
  finally { saving.value = false }
}
function reset() {
  if (isUsage.value) draft.value = { ...draft.value, usage: defaultUsageFontSettings() }
  else if (isDock.value) draft.value = { ...draft.value, dock: defaultDockFontSettings() }
  else draft.value = { ...defaultDisplaySettings(), dock: { ...draft.value.dock }, usage: { ...draft.value.usage } }
  feedback.value = ''
}
</script>

<template>
  <MailOverlay :open="store.displayEditorOpen" :label="editorTitle" variant="display-settings-dialog" @close="close">
    <header class="mail-dialog-header display-dialog-header"><div><span class="display-aa">Aa</span><div><h2>{{ editorTitle }}</h2><p>{{ editorSubtitle }}</p></div></div><button class="icon-button" aria-label="关闭字体配置" :disabled="saving" @click="close"><AppIcon name="close" :size="20" /></button></header>
    <div class="display-dialog-body">
      <form id="display-settings-form" class="display-controls" @submit.prevent="save">
        <section><h3>{{ isUsage ? '统计窗口字号' : isDock ? '吸附字体大小' : '字体大小' }}</h3><div class="display-font-presets" role="group" aria-label="字号预设"><button v-for="preset in presets" :key="preset.scale" type="button" :class="{ selected: fonts.scale === preset.scale }" :aria-pressed="fonts.scale === preset.scale" @click="fonts.scale = preset.scale">{{ preset.label }}</button></div>
          <label class="display-scale-label" for="display-scale"><span>整体缩放</span><output>{{ fonts.scale }}%<small v-if="!selectedPreset">自定义</small></output></label>
          <input id="display-scale" v-model.number="fonts.scale" class="display-scale-slider" type="range" :min="scaleMin" :max="scaleMax" step="1" aria-label="整体缩放" />
          <div class="display-scale-ticks" aria-hidden="true">
            <span v-for="tick in scaleTicks" :key="tick.scale" :style="{ left: tick.position }">{{ tick.scale }}%</span>
          </div>
          <div class="display-size-fields"><label v-for="field in activeFields" :key="field.key"><span>{{ field.label }}</span><span class="display-stepper"><button type="button" :aria-label="`减小${field.label}`" :disabled="fieldValue(field.key) <= field.min" @click="step(field.key, -1)">−</button><input :value="fieldValue(field.key)" @input="updateField(field.key, $event)" :aria-label="`${field.label}字号`" type="number" :min="field.min" :max="field.max" step="1" required /><span>px</span><button type="button" :aria-label="`增大${field.label}`" :disabled="fieldValue(field.key) >= field.max" @click="step(field.key, 1)">+</button></span></label></div>
          <p class="display-control-hint">{{ scopeHint }}</p>
        </section>
        <section v-if="!isDock && !isUsage" class="display-window-section"><h3>邮件弹窗尺寸</h3><div class="display-window-presets" role="group" aria-label="邮件弹窗尺寸"><button v-for="preset in MAIL_WINDOW_PRESETS" :key="preset.id" type="button" :class="{ selected: draft.mailWindow === preset.id }" :aria-pressed="draft.mailWindow === preset.id" @click="draft.mailWindow = preset.id"><AppIcon name="monitor" :size="28" /><span><strong>{{ preset.label }}</strong><small>{{ preset.width }} × {{ preset.height }}</small></span><AppIcon v-if="draft.mailWindow === preset.id" name="check" :size="15" class="display-preset-check" /></button></div><p class="display-control-hint">超出屏幕时自动适配。<br />可拖动边缘调整；全屏时自动取消圆角。</p></section>
      </form>
      <section class="display-preview-column"><h3>实时预览</h3><template v-if="isDock"><div class="display-preview-tabs" role="tablist" aria-label="吸附布局预览"><button v-for="layout in dockLayouts" :key="layout.edge" type="button" role="tab" :aria-selected="dockEdge === layout.edge" :class="{ selected: dockEdge === layout.edge }" @click="dockEdge = layout.edge">{{ layout.title }}</button></div><div class="dock-preview-providers" role="group" aria-label="吸附模型预览"><button v-for="provider in (['codex', 'deepseek', 'mail'] as const)" :key="provider" type="button" :class="{ selected: dockProvider === provider }" :aria-pressed="dockProvider === provider" @click="dockProvider = provider">{{ { codex: 'Codex', deepseek: 'DeepSeek', mail: '邮箱' }[provider] }}</button></div><DockFontPreview :settings="draft.dock" :edge="dockEdge" :provider="dockProvider" /></template><template v-else-if="isUsage"><div class="display-preview-tabs" role="tablist" aria-label="统计窗口预览"><button type="button" role="tab" aria-selected="true" class="selected">统计窗口</button></div><UsageFontPreview :settings="draft.usage" :theme="store.settings.theme" /></template><template v-else><div class="display-preview-tabs" role="tablist" aria-label="预览内容"><button type="button" role="tab" :aria-selected="tab === 'quota'" :class="{ selected: tab === 'quota' }" @click="tab = 'quota'">额度详情</button><button type="button" role="tab" :aria-selected="tab === 'mail'" :class="{ selected: tab === 'mail' }" @click="tab = 'mail'">邮件阅读</button></div><DisplaySettingsPreview :settings="draft" :tab="tab" /></template></section>
    </div>
    <footer class="display-dialog-footer"><button type="button" class="display-reset" :disabled="saving" @click="reset">恢复默认</button><p v-if="feedback" class="display-save-feedback" role="alert">{{ feedback }}</p><div><button class="mail-secondary-button" :disabled="saving" @click="close">取消</button><button class="mail-primary-button" type="submit" form="display-settings-form" :disabled="saving">{{ saving ? '正在保存…' : '保存设置' }}</button></div></footer>
  </MailOverlay>
</template>
