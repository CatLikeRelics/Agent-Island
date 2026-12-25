import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, disposePinia, setActivePinia, type Pinia } from 'pinia'
import { useMailStore } from '../src/stores/mail'
import { createMailAccounts, createMailMessages } from '../src/providers/mailMock'

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }))
vi.mock('../src/desktop/bridge', () => ({ isDesktop: true, invoke, errorText: (error: unknown) => String(error) }))
let pinia: Pinia
beforeEach(() => { pinia = createPinia(); setActivePinia(pinia); invoke.mockReset() })
afterEach(() => disposePinia(pinia))
function seed() { const mail = useMailStore(); mail.accounts = createMailAccounts(); mail.messages = createMailMessages('normal', Date.now()); return mail }

describe('clear unread mail', () => {
  it('shows live delivery and polling fallback per account', () => {
    const mail = seed(); mail.deliveryModes = { work: 'idle', personal: 'idle' }; expect(mail.deliveryLabel).toBe('实时监听')
    mail.deliveryModes.personal = 'polling'; expect(mail.deliveryLabel).toBe('实时 + 自动刷新')
    mail.deliveryModes.work = 'polling'; expect(mail.deliveryLabel).toBe('自动刷新')
    mail.deliveryModes.work = 'reconnecting'; expect(mail.deliveryLabel).toBe('监听重连中')
  })
  it('marks the selected account without changing the other account or current selection', async () => {
    const mail = seed(); mail.accountFilter = 'work'; const selection = mail.selectedMessageId
    invoke.mockResolvedValue({ accountIds: ['work'], count: 5, errors: [] })
    await mail.markAllRead()
    expect(invoke).toHaveBeenCalledWith('mail_mark_all_read', { accountId: 'work' })
    expect(mail.filteredUnreadCount).toBe(0); expect(mail.unreadCount).toBe(1)
    expect(mail.selectedMessageId).toBe(selection); expect(mail.readAllFeedback).toContain('5')
  })
  it('reverts only failed accounts when one server rejects the update', async () => {
    const mail = seed(); invoke.mockResolvedValue({ accountIds: ['work'], count: 1, errors: ['个人邮箱：连接超时'] })
    await mail.markAllRead()
    expect(mail.messages.find(message => message.id === 'login-code')!.read).toBe(true)
    expect(mail.messages.find(message => message.id === 'parcel')!.read).toBe(false)
    expect(mail.readAllFeedback).toContain('连接超时')
  })
  it('rolls back on command failure and enables retry', async () => {
    const mail = seed(); invoke.mockRejectedValue('网络不可用')
    await mail.markAllRead(); expect(mail.unreadCount).toBe(2); expect(mail.markingAllRead).toBe(false)
    expect(mail.readAllFeedback).toBe('网络不可用')
  })
  it('ignores repeated clicks while a request is pending', async () => {
    const mail = seed(); let complete!: (result: unknown) => void
    invoke.mockImplementation(() => new Promise(resolve => { complete = resolve }))
    const request = mail.markAllRead(); await mail.markAllRead(); expect(invoke).toHaveBeenCalledTimes(1)
    complete({ accountIds: ['work', 'personal'], count: 2, errors: [] }); await request
    expect(mail.unreadCount).toBe(0)
  })
  it('keeps a newer manual unread change when the older bulk request finishes', async () => {
    const mail = seed(); mail.selectedMessageId = 'login-code'; let complete!: (result: unknown) => void
    invoke.mockImplementation((command: string) => command === 'mail_mark_all_read' ? new Promise(resolve => { complete = resolve }) : Promise.resolve())
    const request = mail.markAllRead(); mail.toggleRead()
    complete({ accountIds: ['work', 'personal'], count: 2, errors: [] }); await request
    expect(mail.selectedMessage!.read).toBe(false)
  })
})
