import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, disposePinia, setActivePinia, type Pinia } from 'pinia'
import { useMailStore } from '../src/stores/mail'
import { usePreviewStore } from '../src/stores/preview'
import { DEFAULT_METRICS, withMailNotification } from '../src/utils/geometry'

let pinia: Pinia
beforeEach(() => { vi.useFakeTimers(); vi.setSystemTime(new Date('2026-11-07T09:00:00+08:00')); pinia = createPinia(); setActivePinia(pinia) })
afterEach(() => { disposePinia(pinia); vi.useRealTimers() })

describe('mail preview state', () => {
  it('renders read Steam-style alphabetic codes until their receipt-based expiry', () => {
    const mail = useMailStore()
    mail.messages = [{ id: 'steam', accountId: 'work', sender: 'Steam 客服', senderAddress: 'noreply@example.com', subject: '您的 Steam 帐户：来自新电脑的访问', text: '请使用支持 HTML 的客户端查看', verificationText: '此处是您访问帐户所需的 Steam 令牌验证码：\n请求来自\nCalifornia, 美国\nYFRDP', receivedAt: new Date(Date.now() - 60_000).toISOString(), read: true }]
    expect(mail.activeCode?.value).toBe('YFRDP')
    expect(mail.hasUnread).toBe(false)
    mail.openReader('steam'); expect(mail.activeCode?.value).toBe('YFRDP')
    vi.advanceTimersByTime(240_001)
    expect(mail.activeCode).toBeUndefined(); expect(mail.messages).toHaveLength(1)
  })
  it('expires a code without deleting the mail or hiding the bell', () => {
    const mail = useMailStore()
    mail.setDemo('expiring')
    expect(mail.codes).toHaveLength(1)
    vi.advanceTimersByTime(20_001)
    expect(mail.codes).toHaveLength(0)
    expect(mail.messages.find(message => message.id === 'login-code')).toBeDefined()
    expect(mail.hasMail).toBe(true)
  })
  it('cycles valid codes and preserves the selection while mail is read', () => {
    const mail = useMailStore(); mail.setDemo('multiple')
    expect(mail.codes).toHaveLength(2)
    expect(mail.activeCode?.value).toBe('A8F2K4')
    mail.nextCode(); expect(mail.activeCode?.value).toBe('482913')
    mail.openReader('design'); expect(mail.activeCode?.value).toBe('482913')
    mail.nextCode(); expect(mail.activeCode?.value).toBe('A8F2K4')
  })
  it('selects another valid code when the selected code expires', () => {
    const mail = useMailStore(); mail.setDemo('multiple'); mail.nextCode()
    vi.advanceTimersByTime(300_000)
    expect(mail.activeCode?.value).toBe('A8F2K4')
  })
  it('filters across account names and read status and marks opened mail read', () => {
    const mail = useMailStore(); mail.accountFilter = 'personal'; mail.readFilter = 'unread'
    expect(mail.filteredMessages.map(message => message.id)).toEqual(['parcel'])
    mail.openReader('parcel'); expect(mail.selectedMessage?.read).toBe(true)
    mail.readFilter = 'unread'; expect(mail.filteredMessages).toHaveLength(0)
    mail.toggleRead(); expect(mail.filteredMessages).toHaveLength(1)
  })
  it('propagates a renamed account without retaining password-like extra fields', () => {
    const mail = useMailStore()
    mail.saveAccount({ ...mail.accounts[0]!, name: '团队收件箱', password: 'do-not-store' } as typeof mail.accounts[number])
    expect(mail.accountName('work')).toBe('团队收件箱')
    expect(JSON.stringify(mail.accounts)).not.toContain('do-not-store')
    mail.accountFilter = 'work'; mail.removeAccount('work')
    expect(mail.accountFilter).toBe('all')
    expect(mail.codes).toHaveLength(0)
    expect(mail.messages.every(message => message.accountId !== 'work')).toBe(true)
  })
  it('hides the bell when unread mail is cleared while keeping read mail available', () => {
    const mail = useMailStore()
    expect(mail.hasUnread).toBe(true)
    mail.messages.forEach(message => { message.read = true })
    expect(mail.unreadCount).toBe(0); expect(mail.hasUnread).toBe(false); expect(mail.hasMail).toBe(true)
    mail.messages[0]!.read = false; expect(mail.hasUnread).toBe(true)
    mail.setDemo('empty'); expect(mail.hasMail).toBe(false); expect(mail.hasUnread).toBe(false)
  })
  it('adds email as a third page and retains it across collapse and refresh', async () => {
    const preview = usePreviewStore()
    expect(preview.pages.map(page => page.id)).toEqual(['codex', 'deepseek', 'mail'])
    preview.stepPage(-1); expect(preview.activePageId).toBe('mail')
    preview.detailOpen = false; preview.dockEdge = 'left'; preview.detailOpen = true
    const refresh = preview.refresh(); await vi.runOnlyPendingTimersAsync(); await refresh
    expect(preview.activePageId).toBe('mail')
    preview.stepPage(1); expect(preview.activePageId).toBe('codex')
    preview.pageScope = 'codex'; expect(preview.pages).toHaveLength(1)
    preview.openMailbox(); expect(preview.activePageId).toBe('mail'); expect(preview.activeTab).toBe('mail')
  })
  it('uses matching dimensions for notification layout, dragging and docking', () => {
    expect(withMailNotification(DEFAULT_METRICS, false)).toBe(DEFAULT_METRICS)
    const metrics = withMailNotification(DEFAULT_METRICS, true)
    expect(metrics.pill).toEqual({ width: 232, height: 44 })
    expect(metrics.sidePill).toEqual({ width: 76, height: 128 })
    expect(DEFAULT_METRICS.pill.width).toBe(200)
  })
})
