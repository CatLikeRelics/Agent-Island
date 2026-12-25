import type { QuotaProvider, QuotaShape, QuotaSnapshot, PreviewScenario } from '../types/quota'

export function createMockSnapshots(scenario: PreviewScenario, shape: QuotaShape, longBalance = false): QuotaSnapshot[] {
  const now = Date.now()
  const status = scenario === 'refreshing' ? 'refreshing' : scenario === 'stale' ? 'stale' : scenario === 'error' ? 'error' : 'ready'
  const observedAt = new Date(now - (scenario === 'stale' ? 12 * 60_000 : 0)).toISOString()
  const missing = shape === 'missing'
  const low = scenario === 'low'
  const depleted = scenario === 'depleted'
  return [
    {
      providerId: 'codex', source: 'mock', observedAt, status,
      error: scenario === 'error' ? '暂时无法获取额度，已保留上次记录。' : undefined,
      periods: [
        { kind: 'period', key: 'week', label: '周额度', remainingPercent: missing ? null : low ? 18 : 72, resetAt: new Date(now + 3 * 86_400_000).toISOString() },
        ...(shape === 'single' ? [] : [{ kind: 'period' as const, key: 'fiveHour', label: '5 小时额度', remainingPercent: missing ? null : low ? 8 : 58, resetAt: new Date(now + 138 * 60_000).toISOString() }]),
      ], balances: [],
    },
    {
      providerId: 'deepseek', source: 'mock', observedAt, status,
      error: scenario === 'error' ? '余额更新失败，请稍后再试。' : undefined,
      available: !depleted,
      periods: [],
      balances: [{ kind: 'money', currency: 'CNY', balance: missing ? null : depleted ? '0.00' : longBalance ? '1234567.89' : '128.50', grantedBalance: depleted ? '0.00' : '28.50', toppedUpBalance: depleted ? '0.00' : longBalance ? '1234539.39' : '100.00' }],
    },
  ]
}

export function createMockProvider(id: QuotaSnapshot['providerId'], snapshot: () => QuotaSnapshot): QuotaProvider {
  return {
    id,
    async fetchQuota() {
      await new Promise((resolve) => setTimeout(resolve, 850))
      return { ...snapshot(), status: 'ready', observedAt: new Date().toISOString() }
    },
  }
}
