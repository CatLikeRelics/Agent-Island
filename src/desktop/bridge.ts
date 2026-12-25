import { reactive } from 'vue'
import { invoke, isTauri } from '@tauri-apps/api/core'
import type { DockEdge, Point, PreviewSettings, QuotaSnapshot } from '../types/quota'
import type { MailAccount, MailMessage } from '../types/mail'

export const isDesktop = typeof window !== 'undefined' && isTauri()
export { invoke }
export interface DockState { edge: DockEdge; anchor: Point | null }
export interface DesktopConfig { settings: PreviewSettings; dock: DockState; accounts: MailAccount[]; codexExecutable: string; codexHome: string; quotaCache: QuotaSnapshot[] }
export interface CodexReport {
  path: string | null
  source: 'manual' | 'desktop' | 'store' | 'runtime' | 'cli' | null
  version: string | null
  status: 'ready' | 'error'
  stage: 'discovery' | 'launch' | 'protocol' | 'login' | 'quota' | null
  message: string | null
  warning: string | null
}
export interface MijiaPlugConfig { enabled: boolean; name: string; ip: string | null; tokenConfigured: boolean }
export interface Bootstrap { config: DesktopConfig; deepseekConfigured: boolean; codexDetected: string | null; codexReport?: CodexReport | null; mijiaPlug: MijiaPlugConfig; autostartError?: string | null }
export interface MailSync { accounts: MailAccount[]; messages: MailMessage[]; errors: string[]; deliveryModes?: Record<string, string> }
export const desktopState = reactive({ ready: false, deepseekConfigured: false, codexDetected: '', codexExecutable: '', codexHome: '', codexReport: null as CodexReport | null, backupOpen: false, backupApplying: false, settingsError: '', startupError: '' })
export const mijiaPlug = reactive<MijiaPlugConfig>({ enabled: false, name: '米家智能插座 3', ip: null, tokenConfigured: false })
export function errorText(error: unknown): string { return typeof error === 'string' ? error : error instanceof Error ? error.message : '操作失败，请稍后重试' }
export function emptyQuota(providerId: 'codex' | 'deepseek'): QuotaSnapshot {
  return { providerId, source: providerId === 'codex' ? 'local' : 'api', observedAt: new Date().toISOString(), status: 'stale', periods: providerId === 'codex' ? [{ kind: 'period', key: 'week', label: '本周', remainingPercent: null }, { kind: 'period', key: 'fiveHour', label: '5 小时', remainingPercent: null }] : [], balances: providerId === 'deepseek' ? [{ kind: 'money', currency: 'CNY', balance: null }] : [] }
}
