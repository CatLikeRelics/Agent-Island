<script setup lang="ts">
import { ref, watchEffect } from 'vue'
import { version } from '../package.json'
import { usePreviewStore } from './stores/preview'
import AppIcon from './components/AppIcon.vue'
import DesktopPreview from './components/DesktopPreview.vue'
import PreviewControls from './components/PreviewControls.vue'
import MailReader from './components/MailReader.vue'
import MailAccountSettings from './components/MailAccountSettings.vue'
import MemoPreviewDialog from './components/MemoPreviewDialog.vue'
import DesktopApp from './components/DesktopApp.vue'
import { isDesktop } from './desktop/bridge'
import { displayStyles } from './utils/display'
import DisplaySettingsDialog from './components/DisplaySettingsDialog.vue'

const store = usePreviewStore()
watchEffect(() => { for (const [name, value] of Object.entries(displayStyles(store.settings.display))) document.documentElement.style.setProperty(name, value) })
const view = ref<'preview' | 'guide'>('preview')
const colors = [{ name: '周额度', value: '#83D9A0', token: '--quota-week' }, { name: '5 小时额度', value: '#89B9ED', token: '--quota-five-hour' }, { name: '低额度', value: '#E6BD75', token: '--color-warning' }, { name: '异常状态', value: '#E98E87', token: '--color-danger' }]
</script>

<template>
  <DesktopApp v-if="isDesktop" />
  <div v-else class="workbench" :class="{ 'focus-mode': store.focusMode }">
    <header class="site-header"><a class="wordmark" href="./" aria-label="Agent Island 首页"><span class="brand-symbol"><AppIcon name="sparkles" :size="22" /></span><span>agent<span class="wordmark-light">island</span><span class="brand-period">.</span></span></a><nav class="site-navigation" aria-label="工作台导航"><button :class="{ active: view === 'preview' }" @click="view = 'preview'">交互预览</button><button :class="{ active: view === 'guide' }" @click="view = 'guide'">样式指南</button></nav><div class="header-meta"><span class="version-label">V {{ version }}</span><span class="demo-badge"><i />演示数据</span></div></header>

    <main>
      <section class="page-intro"><div><p class="eyebrow"><span />YOUR QUIET DESKTOP COMPANION</p><h1>额度在眼前，<span>专注在当下。</span></h1><p class="intro-description">Codex 与 DeepSeek，一个灵动窗就够了。</p></div><span class="intro-edition">DESIGN PREVIEW<span>01 / 交互样式稿</span></span></section>

      <template v-if="view === 'preview'">
        <div class="preview-toolbar"><div class="preview-title"><AppIcon name="monitor" :size="16" /><h2>工作区</h2><span class="toolbar-divider" /><span>Windows 桌面模拟</span></div><div class="preview-toolbar-actions"><button @click="store.reset"><AppIcon name="reset" :size="14" /><span>重置预览</span></button><button :class="{ active: store.focusMode }" :aria-pressed="store.focusMode" @click="store.focusMode = !store.focusMode"><AppIcon :name="store.focusMode ? 'collapse' : 'expand'" :size="15" /><span>{{ store.focusMode ? '退出专注' : '专注预览' }}</span></button></div></div>
        <div class="preview-layout"><DesktopPreview /><PreviewControls v-if="!store.focusMode" /></div>
        <div class="preview-caption"><p><span class="keyboard-key">拖动</span>移动胶囊<span class="caption-dot">·</span><span class="keyboard-key">{{ store.settings.detailTrigger === 'hover' ? '悬浮' : '单击' }}</span>展开详情<span class="caption-dot">·</span><span class="keyboard-key">Esc</span>收起面板</p><span>为你的工作流，留一点呼吸感。<AppIcon name="sparkles" :size="12" /></span></div>
      </template>

      <section v-else class="style-guide" aria-label="样式指南">
        <div class="guide-intro"><span class="eyebrow">DESIGN FOUNDATIONS</span><h2>精修，从这些细节开始。</h2><p>界面与桌面容器独立，调整样式即可同步到胶囊和详情面板。</p></div>
        <div class="guide-colors"><article v-for="color in colors" :key="color.token"><span :style="{ background: color.value }" /><h3>{{ color.name }}</h3><code>{{ color.value }}</code><small>{{ color.token }}</small></article></div>
        <div class="guide-specs"><article><AppIcon name="floating" :size="24" /><h3>小巧，但不拥挤</h3><p>顶部展开 420 × 204 px<br />侧边展开 252 × 360 px<br />每页一个模型，分页仅显示圆点</p></article><article><AppIcon name="sparkles" :size="24" /><h3>温和地融入桌面</h3><p>收起后恢复原胶囊位置<br />支持顶部和左右吸附，贴边侧直角<br />悬浮打开与点击打开可切换</p></article><article><AppIcon name="code" :size="24" /><h3>统一的样式入口</h3><p><code>src/styles/tokens.css</code><br />修改颜色、圆角和尺寸变量<br />在右侧控制台验证各种状态</p></article></div>
        <button class="guide-back" @click="view = 'preview'">返回交互预览<AppIcon name="arrow" :size="16" /></button>
      </section>
    </main>
    <footer class="site-footer"><span>AGENT ISLAND <span class="footer-slash">/</span> 轻一点，专注一点。</span><span>CRAFTED FOR YOUR FLOW <span class="footer-orbit">✳</span></span></footer>
    <MailReader /><MailAccountSettings /><MemoPreviewDialog />
  </div>
  <DisplaySettingsDialog />
</template>
