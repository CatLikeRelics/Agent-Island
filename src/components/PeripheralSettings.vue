<script setup lang="ts">
import { getCurrentWindow } from '@tauri-apps/api/window'
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from 'vue'
import { usePeripheralDisplay } from '../composables/usePeripheralDisplay'
import type { UsageWindowAction, UsageWindowDirection } from '../composables/useUsageStatsWindow'
import { errorText, invoke, isDesktop } from '../desktop/bridge'
import type { BatteryStatus, BatteryStyle, PeripheralDevice, PeripheralDeviceOptions, PeripheralDisplay, PeripheralSnapshot, PeripheralState } from '../types/peripherals'
import AppIcon from './AppIcon.vue'
import PeripheralBatteryGlyph from './PeripheralBatteryGlyph.vue'

const modes: { value: BatteryStyle; label: string }[] = [
  { value: 'ring', label: '圆环' }, { value: 'percentage', label: '百分比' }, { value: 'segmented', label: '三段式圆环' },
]
const colors = [
  { value: '#3A9960', label: '绿色' }, { value: '#0EA5E9', label: '蓝色' }, { value: '#7C64E8', label: '紫色' },
  { value: '#D88436', label: '橙色' }, { value: '#818799', label: '灰色' },
]
const states: Record<BatteryStatus, string> = {
  online: '已连接', sleeping: '休眠或未连接', offline: '已断开', timeout: '读取超时', unsupported: '电量未适配', unknown: '电量未知',
}
const taskbarHints: Record<string, string> = {
  noDevices: '暂时没有符合显示条件的设备。',
  noTaskbar: '所选屏幕当前没有可用的任务栏。',
  noAnchor: '正在等待可用的应用图标边界。',
  noSpace: '应用图标右侧空间不足，组件暂时隐藏。',
  hidden: '任务栏或全屏应用当前隐藏了组件。',
}
const displaySettings = usePeripheralDisplay(async draft => {
  return isDesktop ? invoke<PeripheralDisplay>('peripherals_display_save', { display: draft }) : draft
})
const { display, saved, dirty, saving, error: displayError } = displaySettings
const gap = computed({
  get: () => display.value.gap,
  set: value => displaySettings.update({ gap: value }, true),
})
const monitorId = computed({
  get: () => display.value.monitorId,
  set: value => displaySettings.update({ monitorId: value }),
})
const snapshot = ref<PeripheralSnapshot>({ devices: [], monitors: [], activeMonitorId: null, taskbarStatus: '' })
const options = ref<Record<string, PeripheralDeviceOptions>>({})
const theme = ref('glass')
const mode = ref<'taskbar' | 'devices'>('devices')
const ready = ref(!isDesktop)
const busy = ref(false)
const closing = ref(false)
const error = ref('')
const backendError = ref('')
const windowError = ref('')
const editing = ref<string>()
const draftName = ref('')
const editingColor = ref<string>()
const draftColor = ref('')
const nameInput = ref<HTMLInputElement>()
let alive = true
let timer: ReturnType<typeof setTimeout> | undefined
let revision = 0
let unlistenClose: (() => void) | undefined

const validColor = computed(() => /^#[0-9a-f]{6}$/i.test(draftColor.value))
const chosenOffline = computed(() => !!display.value.monitorId && !snapshot.value.monitors.some(screen => screen.id === display.value.monitorId))
const previewDevices = computed(() => snapshot.value.devices.filter(shown))
const styleSample = computed(() => previewDevices.value.find(device => device.percent !== null) ?? previewDevices.value[0])
const resizeDirections: UsageWindowDirection[] = ['north', 'south', 'east', 'west', 'northEast', 'northWest', 'southEast', 'southWest']

async function controlWindow(action: UsageWindowAction, direction?: UsageWindowDirection) {
  if (!isDesktop || closing.value) return
  if (action === 'close') closing.value = true
  windowError.value = ''
  try {
    if (action === 'close' && !(await displaySettings.flush())) return
    await invoke('peripherals_window_action', direction ? { action, direction } : { action })
  } catch (failure) {
    windowError.value = errorText(failure)
  } finally {
    if (action === 'close') closing.value = false
  }
}

function onHeaderPress(event: PointerEvent) {
  if (event.button === 0 && event.detail < 2 && !(event.target as Element).closest('button')) void controlWindow('drag')
}

function onHeaderDoubleClick(event: MouseEvent) {
  if (!(event.target as Element).closest('button')) void controlWindow('toggleMaximize')
}

function onResizePress(event: PointerEvent, direction: UsageWindowDirection) {
  if (event.button !== 0) return
  event.preventDefault()
  void controlWindow('resize', direction)
}

function isCharging(device?: PeripheralDevice) {
  return device?.status === 'online' && !device.stale && device.percent !== null && device.charging === true
}
function shown(device: PeripheralDevice) { return options.value[device.id]?.visible ?? device.supported }
function deviceName(device: PeripheralDevice) { return options.value[device.id]?.name || device.model }
function deviceColor(device: PeripheralDevice) { return options.value[device.id]?.color ?? saved.value.color }
function captureNameInput(element: unknown) { if (element instanceof HTMLInputElement) nameInput.value = element }

async function refresh() {
  if (!alive) return
  try {
    if (!busy.value) {
      const requestRevision = revision
      const displayRevision = displaySettings.revision()
      const data = await invoke<PeripheralState>('peripherals_state')
      if (!alive || busy.value || requestRevision !== revision) return
      snapshot.value = data.snapshot
      options.value = data.preferences.devices
      theme.value = data.theme
      displaySettings.hydrate(data.preferences.display, displayRevision)
      backendError.value = data.error ?? ''
      ready.value = true
    }
  } catch (failure) {
    if (alive) backendError.value = errorText(failure)
  } finally {
    if (alive) timer = setTimeout(refresh, 750)
  }
}

async function startEdit(device: PeripheralDevice) {
  editing.value = device.id
  draftName.value = options.value[device.id]?.name ?? ''
  await nextTick()
  nameInput.value?.focus()
}

async function saveDevice(device: PeripheralDevice, changes: Partial<Pick<PeripheralDeviceOptions, 'name' | 'visible' | 'color'>>) {
  if (busy.value) return false
  busy.value = true
  revision++
  error.value = ''
  try {
    const entry = await invoke<PeripheralDeviceOptions>('peripherals_device_save', {
      id: device.id, name: options.value[device.id]?.name ?? null, visible: shown(device),
      color: options.value[device.id]?.color ?? null, ...changes,
    })
    options.value = { ...options.value, [device.id]: entry }
    return true
  } catch (failure) {
    error.value = errorText(failure)
    return false
  } finally { busy.value = false }
}

async function saveName(device: PeripheralDevice, name: string | null) {
  if (await saveDevice(device, { name })) editing.value = undefined
}

function toggleColors(device: PeripheralDevice) {
  const opening = editingColor.value !== device.id
  editingColor.value = opening ? device.id : undefined
  if (opening) draftColor.value = deviceColor(device)
}

async function saveColor(device: PeripheralDevice, color: string | null) {
  if (await saveDevice(device, { color })) editingColor.value = undefined
}

onMounted(() => {
  if (!isDesktop) return
  void refresh()
  void getCurrentWindow().onCloseRequested(event => {
    event.preventDefault()
    void controlWindow('close')
  }).then(unlisten => {
    if (alive) unlistenClose = unlisten
    else unlisten()
  }).catch(failure => {
    if (alive) windowError.value = errorText(failure)
  })
})
onBeforeUnmount(() => {
  alive = false
  clearTimeout(timer)
  displaySettings.clearTimer()
  unlistenClose?.()
})
</script>

<template>
  <main class="peripheral-settings" :data-theme="theme" aria-labelledby="peripheral-title">
    <header class="peripheral-header" @pointerdown="onHeaderPress" @dblclick="onHeaderDoubleClick">
      <h1 id="peripheral-title">外设电量</h1>
      <div class="peripheral-nav" aria-label="外设设置">
        <button type="button" :aria-pressed="mode === 'taskbar'" @click="mode = 'taskbar'"><AppIcon name="monitor" :size="15" />任务栏显示</button>
        <button type="button" :aria-pressed="mode === 'devices'" @click="mode = 'devices'"><AppIcon name="mouse" :size="15" />设备管理</button>
      </div>
      <div v-if="isDesktop" class="peripheral-window-buttons" role="group" aria-label="窗口控制">
        <button type="button" title="最小化" aria-label="最小化" @click="controlWindow('minimize')"><AppIcon name="minimize" :size="16" /></button>
        <button type="button" title="最大化或还原" aria-label="最大化或还原" @click="controlWindow('toggleMaximize')"><AppIcon name="maximize" :size="16" /></button>
        <button class="peripheral-window-close" type="button" title="关闭" aria-label="关闭外设电量窗口" @click="controlWindow('close')"><AppIcon name="close" :size="16" /></button>
      </div>
    </header>
    <template v-if="isDesktop">
      <span v-for="direction in resizeDirections" :key="direction" class="peripheral-resize" :class="'resize-' + direction" aria-hidden="true" @pointerdown="onResizePress($event, direction)" />
    </template>

    <div v-if="mode === 'taskbar'" class="peripheral-page peripheral-taskbar-page">
      <h2>任务栏预览 <small v-if="!previewDevices.length">示例</small></h2>
      <div class="peripheral-preview" :aria-label="'任务栏预览，应用图标右侧间隔 ' + display.gap + ' 像素显示电量'">
        <span class="preview-apps" aria-hidden="true"><AppIcon name="monitor" /><AppIcon name="mail" /><AppIcon name="code" /></span>
        <span class="preview-batteries" :style="{ marginInlineStart: display.gap + 'px' }" :class="{ 'preview-disabled': !display.enabled }">
          <span v-for="device in previewDevices" :key="device.id" :title="deviceName(device)">
            <PeripheralBatteryGlyph :style-mode="display.style" :percent="device.percent" :color="deviceColor(device)" :charging="isCharging(device)" />
          </span>
          <PeripheralBatteryGlyph v-if="!previewDevices.length" :style-mode="display.style" :percent="76" :color="saved.color" :charging="false" />
        </span>
        <span class="preview-tray" aria-hidden="true"><AppIcon name="down" :size="12" /><AppIcon name="clock" :size="14" /></span>
      </div>
      <div class="setting-row"><span>显示设备电量</span><button class="toggle" type="button" role="switch" aria-label="显示设备电量" :aria-checked="display.enabled" :disabled="!ready || closing" @click="displaySettings.update({ enabled: !display.enabled })"><span /></button></div>
      <div class="setting-row"><span>显示位置</span><span class="peripheral-value">应用图标旁边</span></div>
      <label class="setting-row peripheral-gap"><span>图标间距</span><span><input v-model.number="gap" aria-label="图标间距" type="range" min="0" max="32" :disabled="!ready || closing" @change="displaySettings.flush()" /> <output>{{ display.gap }} px</output></span></label>
      <label class="setting-row"><span>显示屏幕</span>
        <span class="select-wrap"><select v-model="monitorId" aria-label="显示屏幕" :disabled="!ready || closing">
          <option :value="null">主屏（自动）</option>
          <option v-if="chosenOffline" :value="display.monitorId">已选屏幕（未连接）</option>
          <option v-for="screen in snapshot.monitors" :key="screen.id" :value="screen.id">{{ screen.name }}{{ screen.primary ? '（主屏）' : '' }}</option>
        </select><AppIcon name="down" :size="12" /></span>
      </label>
      <p v-if="chosenOffline && display.enabled" class="peripheral-note">已选屏幕断开时暂时显示在主屏。</p>
      <p v-if="display.enabled && taskbarHints[snapshot.taskbarStatus] && !dirty && !saving" class="peripheral-note">{{ taskbarHints[snapshot.taskbarStatus] }}</p>
      <h2>电量样式</h2>
      <div class="peripheral-modes" role="group" aria-label="电量样式">
        <button v-for="item in modes" :key="item.value" type="button" :aria-pressed="display.style === item.value" :disabled="!ready || closing" @click="displaySettings.update({ style: item.value })">
          <PeripheralBatteryGlyph :style-mode="item.value" :percent="styleSample ? styleSample.percent : 76" :color="styleSample ? deviceColor(styleSample) : saved.color" :charging="isCharging(styleSample)" />
          <span>{{ item.label }}</span>
        </button>
      </div>
    </div>

    <div v-else class="peripheral-page">
      <p v-if="!snapshot.devices.length" class="peripheral-note">{{ !isDesktop ? 'Windows 桌面版可管理本机外设。' : ready ? '尚未发现可列出的外设。' : '正在枚举外设…' }}</p>
      <div v-for="device in snapshot.devices" :key="device.id" class="peripheral-device">
        <div class="peripheral-device-head">
          <AppIcon name="mouse" :size="17" />
          <div class="peripheral-identity">
            <div class="peripheral-name"><strong>{{ deviceName(device) }}</strong><button v-if="editing !== device.id" class="peripheral-edit" type="button" :aria-label="'编辑 ' + deviceName(device) + ' 的名称'" @click="startEdit(device)"><AppIcon name="edit" :size="14" /></button></div>
            <small v-if="options[device.id]?.name">{{ device.model }}</small>
          </div>
          <div class="peripheral-device-actions">
            <button class="peripheral-color-button" type="button" :aria-label="'设置 ' + deviceName(device) + ' 的任务栏颜色'" :aria-expanded="editingColor === device.id" title="任务栏颜色" @click="toggleColors(device)">
              <span :style="{ background: deviceColor(device) }" />任务栏颜色
            </button>
            <button class="toggle" type="button" role="switch" :aria-label="'在任务栏显示 ' + deviceName(device)" :aria-checked="shown(device)" :disabled="busy" @click="saveDevice(device, { visible: !shown(device) })"><span /></button>
          </div>
        </div>
        <div class="peripheral-details">
          <span>{{ device.connection }}</span>
          <span :class="{ 'peripheral-online': device.status === 'online' && !device.stale }">{{ device.stale ? '上次读数' : states[device.status] || states.unknown }}</span>
          <strong v-if="device.percent !== null" :class="{ 'peripheral-online': !device.stale }">{{ device.percent }}%</strong><span v-else>—</span>
          <span v-if="isCharging(device)" class="peripheral-online peripheral-charging"><AppIcon name="bolt" :size="13" />充电中</span>
          <small v-if="device.receiver">{{ device.receiver }}</small>
        </div>
        <p v-if="device.batteryHint" class="peripheral-note">{{ device.batteryHint }}</p>
        <form v-if="editing === device.id" class="peripheral-edit-form" @submit.prevent="saveName(device, draftName)" @keydown.esc.stop="editing = undefined">
          <input :ref="captureNameInput" v-model="draftName" :placeholder="device.model" maxlength="64" aria-label="设备名称" :disabled="busy" />
          <div><button class="mail-primary-button" :disabled="busy">保存</button><button class="mail-secondary-button" type="button" :disabled="busy" @click="editing = undefined">取消</button><button class="mail-secondary-button" type="button" :disabled="busy" @click="saveName(device, null)">恢复默认名称</button></div>
        </form>
        <form v-if="editingColor === device.id" class="peripheral-color-form" @submit.prevent="saveColor(device, draftColor)" @keydown.esc.stop="editingColor = undefined">
          <div class="peripheral-colors" role="group" aria-label="预设颜色">
            <button v-for="preset in colors" :key="preset.value" type="button" :style="{ background: preset.value }" :aria-label="preset.label" :aria-pressed="draftColor.toUpperCase() === preset.value" :disabled="busy" @click="draftColor = preset.value">
              <AppIcon v-if="draftColor.toUpperCase() === preset.value" name="check" :size="13" />
            </button>
          </div>
          <input v-model.trim="draftColor" aria-label="自定义 HEX 颜色" maxlength="7" placeholder="#RRGGBB" :aria-invalid="!validColor" :disabled="busy" />
          <button type="submit" class="mail-primary-button" :disabled="busy || !validColor">保存颜色</button>
          <button type="button" class="mail-secondary-button" :disabled="busy" @click="saveColor(device, null)">恢复默认颜色</button>
          <p v-if="!validColor" class="peripheral-note peripheral-error">请输入 #RRGGBB 格式的颜色。</p>
        </form>
      </div>
    </div>

    <p v-if="windowError || displayError || error || backendError" class="peripheral-note peripheral-error" role="status">{{ windowError || displayError || error || backendError }}</p>
  </main>
</template>

<style scoped>
:global(html.peripheral-settings-mode),
:global(.peripheral-settings-mode body),
:global(.peripheral-settings-mode #app) { height: 100%; overflow: hidden; background: transparent; }
.peripheral-settings, .peripheral-page { display: grid; align-content: start; gap: var(--space-sm); min-width: 0; }
.peripheral-settings {
  --panel-opacity: 1;
  --detail-font-meta: 12px;
  --peripheral-card-radius: 16px;
  --peripheral-control-radius: 12px;
  height: 100dvh;
  grid-template-rows: auto minmax(0, 1fr) auto;
  padding: 18px clamp(16px, 4vw, 36px);
  gap: var(--space-md);
  border-radius: var(--panel-radius);
  overflow: hidden;
  background: var(--surface-bg);
  color: var(--surface-text);
}
.peripheral-header { display: flex; flex-wrap: wrap; align-items: center; gap: var(--space-sm); padding-bottom: var(--space-md); border-bottom: 1px solid var(--surface-line); user-select: none; }
.peripheral-nav { margin-inline-start: auto; }
.peripheral-window-buttons { display: inline-flex; align-items: center; gap: 3px; flex: none; }
.peripheral-window-buttons button { display: grid; place-items: center; width: 29px; height: 30px; border-radius: var(--peripheral-control-radius); color: var(--surface-muted); }
.peripheral-window-buttons button:hover { background: var(--surface-raised); color: var(--surface-text); }
.peripheral-window-buttons .peripheral-window-close:hover { background: #c94b4b; color: #fff; }
.peripheral-resize { position: fixed; z-index: 2; touch-action: none; }
.resize-north, .resize-south { inset-inline: 16px; height: 5px; cursor: ns-resize; }
.resize-north { top: 0; }
.resize-south { bottom: 0; }
.resize-west, .resize-east { inset-block: 16px; width: 5px; cursor: ew-resize; }
.resize-west { left: 0; }
.resize-east { right: 0; }
.resize-northWest, .resize-northEast, .resize-southWest, .resize-southEast { width: 16px; height: 16px; }
.resize-northWest { top: 0; left: 0; cursor: nwse-resize; }
.resize-northEast { top: 0; right: 0; cursor: nesw-resize; }
.resize-southWest { bottom: 0; left: 0; cursor: nesw-resize; }
.resize-southEast { bottom: 0; right: 0; cursor: nwse-resize; }
.peripheral-page { overflow-y: auto; padding: 4px 5px 6px; margin-inline: -5px; scrollbar-width: thin; scrollbar-color: var(--surface-faint) transparent; }
.peripheral-header h1 { margin: 0; font-size: 23px; font-weight: 650; }
.peripheral-page h2 { display: flex; align-items: baseline; gap: var(--space-xs); margin: var(--space-xs) 0 0; font-size: 14px; color: var(--surface-text); }
.peripheral-taskbar-page h2 { font-size: 17px; }
.peripheral-taskbar-page .setting-row { min-height: 46px; font-size: 14px; }
.peripheral-taskbar-page .select-wrap select { font-size: 13px; }
.peripheral-taskbar-page .peripheral-modes button { font-size: 14px; }
.peripheral-taskbar-page .peripheral-note { font-size: 13px; }
.peripheral-settings small, .peripheral-note, .peripheral-value { color: var(--surface-muted); }
.peripheral-nav, .peripheral-colors, .peripheral-edit-form > div, .peripheral-color-form, .peripheral-device-actions { display: flex; flex-wrap: wrap; align-items: center; gap: var(--space-sm); }
.peripheral-nav button, .peripheral-modes button { display: inline-flex; align-items: center; justify-content: center; gap: var(--space-xs); background: var(--surface-raised); border: 1px solid var(--surface-line); border-radius: var(--peripheral-control-radius); padding: 6px 8px; color: var(--surface-muted); }
.peripheral-nav button[aria-pressed=true], .peripheral-modes button[aria-pressed=true] { background: var(--surface-selected); border-color: var(--quota-week); color: var(--surface-text); }
.peripheral-preview { display: flex; align-items: center; min-width: 0; padding: 6px 8px; min-height: 42px; border: 1px solid var(--surface-line); border-radius: var(--peripheral-card-radius); background: var(--surface-inset); color: var(--surface-text); }
.peripheral-preview > span { display: inline-flex; align-items: center; }
.preview-apps, .preview-tray { gap: 5px; }
.preview-batteries { gap: var(--space-xs); overflow-x: auto; }
.preview-batteries > span { display: inline-flex; flex: none; }
.preview-apps svg { border-radius: 5px; background: var(--surface-raised); padding: 2px; box-sizing: content-box; }
.preview-tray { margin-inline-start: auto; padding-inline-start: 4px; color: var(--surface-muted); }
.preview-disabled { opacity: .55; }
.peripheral-gap > span:last-child { display: flex; align-items: center; gap: 4px; }
.peripheral-gap input { width: clamp(42px, 13vw, 125px); accent-color: var(--quota-week); }
.peripheral-gap output { min-width: 32px; text-align: end; white-space: nowrap; color: var(--surface-muted); }
.peripheral-page select { max-width: clamp(115px, 45vw, 208px); border-radius: var(--peripheral-control-radius); }
.peripheral-device { display: grid; gap: 4px; padding: var(--space-sm) var(--space-md); background: var(--surface-inset); border: 1px solid var(--surface-line); border-radius: var(--peripheral-card-radius); }
.peripheral-device-head { display: flex; align-items: center; gap: var(--space-sm); }
.peripheral-device-actions { margin-inline-start: auto; justify-content: flex-end; flex-shrink: 0; }
.peripheral-color-button { display: inline-flex; align-items: center; gap: var(--space-xs); color: var(--surface-text); padding: 4px 8px; font-size: var(--detail-font-meta); border: 1px solid var(--surface-line); border-radius: var(--peripheral-control-radius); }
.peripheral-color-button > span { width: 11px; height: 11px; border-radius: 50%; border: 1px solid var(--surface-border); }
.peripheral-identity, .peripheral-edit-form { display: grid; min-width: 0; }
.peripheral-identity { gap: 3px; }
.peripheral-edit-form { margin-top: var(--space-xs); gap: var(--space-md); }
.peripheral-edit-form input { min-height: 36px; }
.peripheral-name, .peripheral-details { display: flex; flex-wrap: wrap; align-items: center; gap: 5px; overflow-wrap: anywhere; }
.peripheral-details { color: var(--surface-muted); font-size: var(--detail-font-meta); }
.peripheral-edit { padding: 1px 2px; color: var(--surface-muted); }
.peripheral-online { color: var(--quota-week); }
.peripheral-charging { display: inline-flex; align-items: center; gap: 2px; white-space: nowrap; }
.peripheral-modes { display: flex; flex-wrap: wrap; gap: var(--space-xs); }
.peripheral-modes button { flex: 1 0 auto; font-size: var(--detail-font-meta); }
.peripheral-colors button { width: 23px; height: 23px; border-radius: 50%; color: #fff; display: grid; place-items: center; padding: 0; }
.peripheral-colors button[aria-pressed=true] { outline: 1px solid var(--surface-text); outline-offset: 2px; }
.peripheral-edit-form input, .peripheral-color-form input { color: var(--surface-text); padding: 5px 9px; border: 1px solid var(--surface-line); border-radius: var(--peripheral-control-radius); background: var(--surface-raised); }
.peripheral-settings .mail-primary-button,
.peripheral-settings .mail-secondary-button { border-radius: var(--peripheral-control-radius); }
.peripheral-color-form { margin-top: 5px; padding-top: var(--space-sm); gap: var(--space-md); border-top: 1px solid var(--surface-line); }
.peripheral-color-form input { width: 85px; font-family: var(--font-mono); }
.peripheral-note { margin: 0; font-size: var(--detail-font-meta); }
.peripheral-error { color: var(--color-danger); }
</style>
