<script setup lang="ts">
import { computed } from 'vue'
import type { DockFontSettings } from '../utils/display'
import type { DockEdge, ProviderId, QuotaPage } from '../types/quota'
import { dockFontStyles } from '../utils/display'
import { createMockSnapshots } from '../providers/mock'
import DockedModelPage from './DockedModelPage.vue'
import AppIcon from './AppIcon.vue'

const props = defineProps<{ settings: DockFontSettings; edge: Exclude<DockEdge, 'none'>; provider: ProviderId | 'mail' }>()
const page = computed<QuotaPage | undefined>(() => props.provider === 'mail' ? undefined : { id: props.provider, title: props.provider === 'codex' ? 'Codex · Plus' : 'DeepSeek', snapshot: createMockSnapshots('normal', 'dual').find(snapshot => snapshot.providerId === props.provider)! })
</script>

<template>
  <div class="dock-font-preview" :style="dockFontStyles(settings)">
    <div class="dock-font-preview-stage">
      <section class="docked-quota-panel product-surface" :class="[`dock-${edge}`, edge === 'top' ? 'layout-horizontal' : 'layout-vertical', { 'is-mail-page': provider === 'mail' }]" aria-label="吸附字号预览" style="--dock-max-width:420px;--dock-max-height:360px">
        <div class="dock-panel-layout">
          <header class="dock-overview-header"><div class="dock-overview-heading"><h2>{{ provider === 'mail' ? '邮箱' : '额度概览' }}</h2><span class="status-indicator"><i /><span class="dock-status-text">状态正常</span></span></div><div class="dock-overview-actions" aria-hidden="true"><AppIcon name="pin" :size="12" /><AppIcon name="refresh" :size="14" /><AppIcon name="settings" :size="14" /></div></header>
          <div class="dock-page-viewport">
            <DockedModelPage v-if="page" :page="page" />
            <article v-else class="mail-page mail-with-code" :class="{ 'mail-horizontal': edge === 'top' }"><section class="verification-card"><div class="verification-heading">验证码</div><div class="verification-copy"><strong class="verification-value">482913</strong><span class="verification-account">工作邮箱</span><span class="verification-countdown">剩余 <time>04:32</time></span><span class="verification-copy-hint">点击复制</span></div></section><div class="mail-recent-list"><div v-for="item in [{ sender: '账号中心', subject: '你的登录验证码', time: '刚刚' }, { sender: '设计组', subject: '周五评审材料已更新', time: '09:12' }]" :key="item.sender" class="mail-summary unread"><span class="mail-unread-dot" /><span class="mail-summary-heading"><strong>{{ item.sender }}</strong><time>{{ item.time }}</time></span><span class="mail-summary-subject">{{ item.subject }}</span></div></div></article>
          </div>
          <div class="quota-pagination" :class="{ 'pagination-horizontal': edge === 'top' }" aria-hidden="true"><span v-if="edge !== 'top'" class="dock-preview-arrow">‹</span><div class="page-dots"><span v-for="item in ['codex', 'deepseek', 'mail']" :key="item" class="page-dot" :class="{ selected: item === provider }"><span /></span></div><span v-if="edge !== 'top'" class="dock-preview-arrow">›</span></div>
        </div>
      </section>
    </div>
    <p class="display-preview-caption">{{ edge === 'top' ? '顶部横向 · 420 × 204' : '侧边竖向 · 252 × 360' }} · 演示数据</p>
    <p class="display-preview-caption">字号较大时可在面板内滚动查看</p>
  </div>
</template>
