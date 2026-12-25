<script setup lang="ts">
import { usePreviewStore } from '../stores/preview'
import type { DockEdge, PreviewScenario, Theme } from '../types/quota'
import AppIcon from './AppIcon.vue'
import DetailTriggerControl from './DetailTriggerControl.vue'
import { useMailStore } from '../stores/mail'
import type { MailDemo } from '../types/mail'

const store = usePreviewStore()
const mail = useMailStore()
function changeMailDemo(event: Event) { mail.setDemo((event.target as HTMLSelectElement).value as MailDemo) }
const docks: Array<{ edge: DockEdge; label: string; icon: string }> = [{ edge: 'none', label: '悬浮', icon: 'floating' }, { edge: 'top', label: '顶部', icon: 'top' }, { edge: 'left', label: '左侧', icon: 'left' }, { edge: 'right', label: '右侧', icon: 'right' }]
const scenarios: Array<{ id: PreviewScenario; label: string; icon: string }> = [{ id: 'normal', label: '正常', icon: 'check' }, { id: 'low', label: '低额度', icon: 'warning' }, { id: 'depleted', label: '余额不足', icon: 'warning' }, { id: 'refreshing', label: '刷新中', icon: 'refresh' }, { id: 'stale', label: '数据过期', icon: 'clock' }, { id: 'error', label: '连接异常', icon: 'offline' }]
const themes: Array<{ id: Theme; label: string }> = [{ id: 'glass', label: '玻璃' }, { id: 'dark', label: '深色' }, { id: 'light', label: '浅色' }, { id: 'gradient', label: '渐变' }]
</script>

<template>
  <aside class="preview-controls" aria-label="预览控制">
    <header class="controls-header"><div><AppIcon name="settings" :size="17" /><h2>预览控制</h2></div><span>PLAYGROUND</span></header>
    <section class="control-section">
      <div class="control-section-heading"><h3>吸附位置</h3><span>也可直接拖动</span></div>
      <div class="dock-options"><button v-for="dock in docks" :key="dock.edge" :class="{ selected: store.dockEdge === dock.edge }" :aria-pressed="store.dockEdge === dock.edge" :aria-label="dock.edge === 'none' ? '自由悬浮' : `${dock.label}吸附`" @click="store.dockEdge = dock.edge"><AppIcon :name="dock.icon" :size="20" /><span>{{ dock.label }}</span></button></div>
    </section>
    <section class="control-section">
      <div class="control-section-heading"><h3>外观主题</h3><span>实时预览</span></div>
      <div class="theme-options"><button v-for="theme in themes" :key="theme.id" :class="{ selected: store.settings.theme === theme.id }" :aria-pressed="store.settings.theme === theme.id" :aria-label="`${theme.label}主题`" @click="store.setTheme(theme.id)"><span class="theme-swatch" :class="`swatch-${theme.id}`"><AppIcon v-if="store.settings.theme === theme.id" name="check" :size="15" /></span><span>{{ theme.label }}</span></button></div>
    </section>
    <section class="control-section">
      <div class="control-section-heading"><h3>数据状态</h3><span class="demo-mini">MOCK</span></div>
      <div class="scenario-options"><button v-for="scenario in scenarios" :key="scenario.id" :class="{ selected: store.scenario === scenario.id }" :aria-pressed="store.scenario === scenario.id" @click="store.setScenario(scenario.id)"><AppIcon :name="scenario.icon" :size="14" /><span>{{ scenario.label }}</span><i v-if="store.scenario === scenario.id" /></button></div>
      <label class="control-select-row"><span>额度结构</span><span class="select-wrap"><select v-model="store.shape" aria-label="额度结构"><option value="dual">周 + 5 小时</option><option value="single">仅周额度</option><option value="missing">数据缺失</option></select><AppIcon name="down" :size="12" /></span></label>
      <label class="control-select-row"><span>模型页面</span><span class="select-wrap"><select v-model="store.pageScope" aria-label="模型页面"><option value="all">额度 + 邮箱</option><option value="codex">仅 Codex</option><option value="deepseek">仅 DeepSeek</option><option value="mail">仅邮箱</option></select><AppIcon name="down" :size="12" /></span></label>
      <label class="control-checkbox"><input v-model="store.longBalance" type="checkbox" /><span class="checkbox-visual"><AppIcon v-if="store.longBalance" name="check" :size="11" /></span><span>测试长金额</span><small>¥1,234,567.89</small></label>
    </section>
    <section class="control-section interaction-section"><div class="control-section-heading"><h3>详情交互</h3><span>打开方式</span></div><DetailTriggerControl label="预览详情打开方式" /><p class="trigger-mode-hint">{{ store.settings.detailTrigger === 'hover' ? '悬浮展开，移入详情可继续操作' : '点击展开，再次点击收起' }}</p><div class="interaction-buttons"><button :class="{ selected: store.detailOpen && store.activeTab === 'quota' }" @click="store.closeSettings(); store.detailOpen = !store.detailOpen"><AppIcon name="eye" :size="15" />{{ store.detailOpen ? '收起详情' : '展开详情' }}</button><button :class="{ selected: store.settingsOpen }" @click="store.openSettings"><AppIcon name="settings" :size="15" />设置面板</button></div></section>
    <section class="control-section mail-preview-controls"><div class="control-section-heading"><h3>邮箱演示</h3><span class="demo-mini">MOCK</span></div><label class="control-select-row"><span>邮件状态</span><span class="select-wrap"><select :value="mail.demo" aria-label="邮件演示状态" @change="changeMailDemo"><option value="normal">有验证码</option><option value="multiple">多条验证码</option><option value="no-code">普通邮件</option><option value="expiring">即将到期 · 20 秒</option><option value="expired">验证码已过期</option><option value="empty">无邮件</option></select><AppIcon name="down" :size="12" /></span></label><div class="interaction-buttons"><button aria-label="预览邮箱分页" @click="store.openMailbox"><AppIcon name="mail" :size="14" />邮箱分页</button><button @click="mail.openAccounts"><AppIcon name="settings" :size="14" />邮箱账号</button></div><label class="control-checkbox"><input v-model="mail.simulateConnectionError" type="checkbox" /><span class="checkbox-visual"><AppIcon v-if="mail.simulateConnectionError" name="check" :size="11" /></span><span>模拟连接失败</span></label></section>
    <footer class="controls-footer"><AppIcon name="info" :size="15" /><p>当前为交互样式稿<br /><span>全部为演示数据，不连接真实账户</span></p></footer>
  </aside>
</template>
