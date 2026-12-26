export type DockEdge = 'none' | 'top' | 'left' | 'right'
export type DetailTrigger = 'click' | 'hover'
export type Theme = 'glass' | 'dark' | 'light' | 'gradient'
export type PreviewScenario = 'normal' | 'low' | 'depleted' | 'refreshing' | 'stale' | 'error'
export type QuotaShape = 'dual' | 'single' | 'missing'
export type QuotaStatus = 'ready' | 'refreshing' | 'stale' | 'error'
export type ProviderId = 'codex' | 'deepseek'
export type IslandPageId = ProviderId | 'mail' | 'power' | 'memo'
export type PageScope = 'all' | IslandPageId

export interface PeriodQuota {
  kind: 'period'
  key: string
  label: string
  remainingPercent: number | null
  resetAt?: string
}

export interface MoneyQuota {
  kind: 'money'
  currency: string
  balance: string | null
  grantedBalance?: string
  toppedUpBalance?: string
}

export interface QuotaSnapshot {
  accountLabel?: string
  providerId: ProviderId
  periods: PeriodQuota[]
  balances: MoneyQuota[]
  source: 'mock' | 'local' | 'api'
  observedAt: string
  status: QuotaStatus
  available?: boolean
  error?: string
}

export interface QuotaProvider {
  id: QuotaSnapshot['providerId']
  fetchQuota(): Promise<QuotaSnapshot>
}

export interface QuotaPage {
  id: ProviderId
  title: string
  snapshot: QuotaSnapshot
}

export type IslandPage = (QuotaPage & { kind: 'quota' }) | { id: 'mail'; title: string; kind: 'mail' } | { id: 'power'; title: string; kind: 'power' } | { id: 'memo'; title: string; kind: 'memo' }

export interface Point { x: number; y: number }
export interface Size { width: number; height: number }

export interface PreviewSettings {
  display: import('../utils/display').DisplaySettings
  theme: Theme
  detailTrigger: DetailTrigger
  refreshSeconds: number
  mailRefreshSeconds: number
  alwaysOnTop: boolean
  autoCollapse: boolean
  autostart: boolean
  hideInFullscreen: boolean
  memoEnabled: boolean
  opacity: number
}
