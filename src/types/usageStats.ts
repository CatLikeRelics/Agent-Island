import type { MoneyQuota, PeriodQuota } from './quota'

/** Token counts read from the local Codex logs. */
export interface UsageTokens {
  inputTokens: number
  outputTokens: number
  totalTokens: number
}

/** One local calendar day of Codex token usage. */
export interface UsageDailyTokens {
  date: string
  inputTokens: number
  outputTokens: number
  totalTokens: number
}

export interface UsageCodex {
  tokens: UsageTokens | null
  periods: PeriodQuota[]
  /** Last year, local `YYYY-MM-DD` days. Missing days are not assumed to be zero. */
  daily: UsageDailyTokens[]
  coverageNote?: string
  error?: string
}

/** A positive balance decrease observed between two successful reads. */
export interface UsageDeepSeekChange {
  currency: string
  decrease: string
  from: string
  to: string
}

/** Positive observed balance decrease attributed to the later sample's local day. */
export interface UsageDailyDecrease {
  date: string
  currency: string
  decrease: string
}

export interface UsageDeepSeek {
  balances: MoneyQuota[]
  changes: UsageDeepSeekChange[]
  /** Last year, grouped per currency. An absent currency-day is unsampled, not zero. */
  daily: UsageDailyDecrease[]
  observedAt?: string
  error?: string
}

/** Payload of the parameterless `usage_stats_read` command. */
export interface UsageStats {
  codex: UsageCodex
  deepseek: UsageDeepSeek
}
