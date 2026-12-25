<script setup lang="ts">
import type { DisplaySettings } from '../utils/display'
import { displayStyles, mailWindowSize } from '../utils/display'
import AppIcon from './AppIcon.vue'
import ProviderIcon from './ProviderIcon.vue'
import QuotaRing from './QuotaRing.vue'

defineProps<{ settings: DisplaySettings; tab: 'quota' | 'mail' }>()
</script>

<template>
  <div class="display-live-preview" :style="displayStyles(settings)">
    <section v-if="tab === 'quota'" class="detail-panel product-surface display-quota-preview" aria-label="额度字号预览">
      <header class="detail-header"><div class="detail-heading"><h2>额度概览</h2></div><div class="detail-actions" aria-hidden="true"><AppIcon name="pin" :size="15" /><AppIcon name="refresh" :size="15" /><AppIcon name="close" :size="15" /></div></header>
      <div class="display-preview-scroll">
        <div class="overview-status"><span class="status-indicator"><i />状态正常</span></div>
        <section class="provider-section"><div class="provider-heading"><span class="provider-logo-box codex-logo-box"><ProviderIcon provider="codex" :size="25" /></span><div><h3>Codex <span class="plan-tag">Plus</span></h3><p>订阅额度</p></div></div>
          <div class="codex-quota-body"><QuotaRing :week="72" :five-hour="58" /><div class="quota-legends"><div v-for="period in [{ label: '5 小时', value: 58, key: 'fiveHour', reset: '今天 17:12 重置' }, { label: '本周', value: 72, key: 'week', reset: '11/11 09:30 重置' }]" :key="period.key" class="quota-legend" :class="`legend-${period.key}`"><div class="legend-top"><span><i />{{ period.label }}</span><strong>{{ period.value }}%</strong></div><div class="quota-progress"><span :style="{ width: `${period.value}%` }" /></div><p><AppIcon name="clock" :size="11" />{{ period.reset }}</p></div></div></div>
        </section>
        <div class="provider-separator" />
        <section class="provider-section deepseek-section"><div class="provider-heading"><span class="provider-logo-box deepseek-logo-box"><ProviderIcon provider="deepseek" :size="27" /></span><div><h3>DeepSeek</h3><p>API 账户余额</p></div></div><div class="balance-main"><div><span class="balance-label">可用余额</span><div class="balance-amount"><span class="balance-currency">¥</span>128<span class="balance-fraction">.50</span></div></div></div><div class="balance-breakdown"><div><span>赠送余额</span><strong>¥28.50</strong></div><span class="breakdown-divider" /><div><span>充值余额</span><strong>¥100.00</strong></div></div></section>
      </div>
      <footer class="detail-footer display-preview-footer"><span><AppIcon name="chart" :size="15" />额度</span><span><AppIcon name="mail" :size="15" />邮箱</span><span><AppIcon name="settings" :size="15" />设置</span><small>AGENT ISLAND</small></footer>
    </section>
    <section v-else class="display-mail-preview product-surface" aria-label="邮件字号预览">
      <header><AppIcon name="mail" :size="16" /><strong>邮箱</strong><span>{{ mailWindowSize(settings.mailWindow).width }} × {{ mailWindowSize(settings.mailWindow).height }}</span></header>
      <div class="display-mail-preview-body"><aside><div>全部邮箱</div><p>全部　未读　已读</p><article v-for="(sender, index) in ['账号中心', '设计组', '产品周报']" :key="sender" :class="{ selected: index === 1 }"><strong>{{ sender }}</strong><span>{{ ['你的登录验证码', '周五评审材料已更新', '本周进展与待办'][index] }}</span><small>工作邮箱</small></article></aside><main><h3>周五评审材料已更新</h3><p class="display-mail-sender">设计组 &lt;design@example.com&gt;</p><p class="display-mail-meta">收件人：工作邮箱　刚刚</p><div class="display-mail-text">大家好，<br /><br />周五的评审材料已更新，请在会议前查看最新版本。<br /><br />会议时间：周五 14:00<br />本次重点：交互流程与视觉细节。<br /><br />谢谢。<br />设计组</div></main></div>
    </section>
    <p class="display-preview-caption">演示数据 · 仅预览</p>
  </div>
</template>
