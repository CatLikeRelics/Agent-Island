import { describe, expect, it } from 'vitest'
import { recognizeVerification, remainingTime } from '../src/utils/mail'
import type { MailMessage } from '../src/types/mail'

const received = '2026-11-07T09:00:00+08:00'
function message(text: string, subject = '你的登录验证码'): MailMessage {
  return { id: 'code', accountId: 'work', sender: '账号中心', senderAddress: 'account@example.com', subject, text, receivedAt: received, read: false }
}

describe('verification emails', () => {
  it('recognizes the Epic-style security code card and its stated validity', () => {
    const code = recognizeVerification(message('您好：\n我们收到了重置您的 Epic Games 密码的请求。\n请使用此代码完成您的密码重置：\n\n482913\n\n该安全码有效时间为 10 分钟。', '您的安全码'))!
    expect(code.value).toBe('482913'); expect(code.expiresAt).toBe(Date.parse(received) + 600_000); expect(code.expirySource).toBe('message')
  })
  it('uses the HTML-derived text when a MIME plain-text alternative omits the code', () => {
    const code = recognizeVerification({ ...message('请使用支持 HTML 的客户端查看邮件。', '您的安全码'), verificationText: '您的安全码\n请使用此代码重置密码\n\n482913\n\n该安全码有效时间为 10 分钟。' })!
    expect(code.value).toBe('482913'); expect(code.expiresAt).toBe(Date.parse(received) + 600_000)
  })
  it('handles a standalone alphanumeric code without mistaking the validity duration for a code', () => {
    expect(recognizeVerification(message('使用下方安全码登录：\n\n**A8F2K4**\n\n10 分钟后失效', '登录安全码'))?.value).toBe('A8F2K4')
    expect(recognizeVerification(message('该安全码有效时间为 10 分钟', '您的安全码'))).toBeUndefined()
    expect(recognizeVerification(message('验证码发送失败。订单编号：\n482913', '验证码发送失败'))).toBeUndefined()
  })
  it('uses the message duration instead of the five minute default', () => {
    const code = recognizeVerification(message('验证码：482913，10 分钟内有效。'))!
    expect(code.value).toBe('482913')
    expect(code.expiresAt).toBe(Date.parse(received) + 600_000)
    expect(code.expirySource).toBe('message')
  })
  it('does not interpret an English word following the subject as the code', () => {
    const code = recognizeVerification(message('Your verification code: A8F2K4\nThis code is valid for 10 minutes.', 'Verification code'))!
    expect(code.value).toBe('A8F2K4')
    expect(code.expiresAt).toBe(Date.parse(received) + 600_000)
  })
  it.each([['验证码：482913，有效期为 20 秒', 20_000], ['OTP: 482913 expires in 2 hours', 7_200_000]])('recognizes seconds and hours: %s', (text, milliseconds) => {
    expect(recognizeVerification(message(text))!.expiresAt).toBe(Date.parse(received) + milliseconds)
  })
  it('recognizes a stated calendar deadline in China time', () => {
    const code = recognizeVerification(message('验证码：482913，有效至 2026-11-07 09:12:00'))!
    expect(code.expiresAt).toBe(Date.parse('2026-11-07T09:12:00+08:00'))
  })
  it('defaults to five minutes from receipt, not the current time', () => {
    const code = recognizeVerification(message('验证码：482913，请勿向他人透露。'))!
    expect(code.expiresAt).toBe(Date.parse(received) + 300_000)
    expect(code.expirySource).toBe('default')
  })
  it('does not turn ordinary tracking or order numbers into verification cards', () => {
    expect(recognizeVerification(message('订单编号 482913 已发货', '您的快件已到达驿站'))).toBeUndefined()
    expect(recognizeVerification(message('Your verification code is not available', '验证码发送失败'))).toBeUndefined()
  })
  it('keeps a zero validity expired and rejects invalid receipt times', () => {
    expect(recognizeVerification(message('验证码：482913，有效期为 0 分钟'))!.expiresAt).toBe(Date.parse(received))
    expect(recognizeVerification({ ...message('验证码：482913'), receivedAt: 'invalid' })).toBeUndefined()
  })
  it('does not display negative remaining time', () => {
    expect(remainingTime(1000, 1001)).toBe('00:00')
    expect(remainingTime(273_000, 1000)).toBe('04:32')
  })
})
