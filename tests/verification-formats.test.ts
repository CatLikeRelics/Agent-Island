import { describe, expect, it } from 'vitest'
import { recognizeVerification } from '../src/utils/mail'
import type { MailMessage } from '../src/types/mail'

function message(text: string, subject = '登录验证'): MailMessage {
  return { id: 'formats', accountId: 'work', sender: '通知', senderAddress: 'notify@example.com', subject, text, receivedAt: '2026-11-17T16:50:00+08:00', read: false }
}

describe('verification format coverage', () => {
  it.each([
    ['验证码：1234', '1234'], ['验证码：123456', '123456'], ['验证码：12345678', '12345678'],
    ['验证码：123456789', '123456789'], ['验证码：1234567890', '1234567890'], ['OTP: 357', '357'],
    ['校验码为【294817】', '294817'], ['动态码：482913', '482913'], ['安全代码是 482913', '482913'],
    ['一次性密码：482913', '482913'], ['临时口令：B7K9Q2', 'B7K9Q2'], ['认证码：482913', '482913'],
    ['验证码：YFRDP', 'YFRDP'], ['Verification code: ABCD', 'ABCD'], ['Your verification code is abcdef', 'abcdef'],
    ['Security code: aBcDeF', 'aBcDeF'], ['验证码：A8F2K4', 'A8F2K4'], ['验证码：a8f2k4', 'a8f2k4'],
    ['验证码：Ab8Kq2Lm9X', 'Ab8Kq2Lm9X'], ['验证码：A8F2K4M6N7Q9', 'A8F2K4M6N7Q9'],
    ['Verification code: 123 456', '123456'], ['Verification code: 123-456', '123456'],
    ['验证码：12 34 56', '123456'], ['验证码：1 2 3 4 5 6', '123456'],
    ['验证码：1 | 2 | 3 | 4 | 5 | 6', '123456'], ['验证码：12│34│56', '123456'],
    ['验证码：\n1\n2\n3\n4\n5\n6', '123456'],
    ['验证码：\nY\nF\nR\nD\nP', 'YFRDP'],
    ['Your code is A B C D E F', 'ABCDEF'], ['Verification code: AB12 CD34', 'AB12CD34'],
    ['Verification code: AB12-CD34', 'AB12-CD34'], ['AB12-CD34 is your verification code', 'AB12-CD34'],
    ['验证码：１２３４５６', '123456'], ['验证码：ＹＦＲＤＰ', 'YFRDP'], ['OTP: ١٢٣٤٥٦', '123456'], ['OTP: ۱۲۳۴۵۶', '123456'],
    ['验证码：48\u200b29\u206013', '482913'], ['验证码：\r\n**482913**', '482913'],
    ['一次性密码：G7#mQ!2p', 'G7#mQ!2p'], ['Verification code: A8_F2-K4', 'A8_F2-K4'],
    ['临时密码：AbCd1234EfGh5678', 'AbCd1234EfGh5678'], ['验证码：123456789012', '123456789012'],
    ['482913 是您的验证码，请勿泄露。', '482913'], ['482913 is your verification code.', '482913'],
    ['Your authentication code is 482913', '482913'], ['Your login code is 482913', '482913'],
    ['Your sign-in code: 482913', '482913'], ['One-time password: 482913', '482913'],
    ['Your verification\ncode is 482913', '482913'],
    ['Your passcode is 482913', '482913'], ['PIN code: 482913', '482913'], ['2FA code: 482913', '482913'],
    ['Code de vérification : 482913', '482913'], ['Código de verificación: 482913', '482913'],
    ['Bestätigungscode: 482913', '482913'], ['Codice di verifica: 482913', '482913'],
    ['Ваш код подтверждения: 482913', '482913'], ['認証コードは 482913 です', '482913'], ['인증번호는 482913 입니다', '482913'],
    ['Steam Guard code you need to access your account:\nRequest from\nCalifornia, United States\nYFRDP\nNot you?', 'YFRDP'],
    ['19897909303，\n看起来您正在尝试使用新设备登录。此处是您访问账户所需的 Steam 令牌验证码：\n请求来自\nCalifornia, 美国\nYFRDP\n不是您？', 'YFRDP'],
    ['Please use the following code to sign in: 482913. Do not share it.', '482913'],
    ['验证码在下方卡片中：\n\n| 482913 |\n\n有效时间为 10 分钟', '482913'],
    ['使用以下验证码登录：\n\nABcDef\n\n有效期 5 分钟', 'ABcDef'],
    ['Steam Guard code:\nRequest from California, United States\n[YFRDP][1]\n\n[1]: https://example.com/help', 'YFRDP'],
  ])('extracts %s', (text, expected) => {
    expect(recognizeVerification(message(text))?.value).toBe(expected)
  })

  it.each([
    ['订单编号：482913\n您的订单已发货。', '发货通知'],
    ['Your order code is 482913', 'Order shipped'],
    ['验证码发送失败。订单编号：\n482913', '验证码发送失败'],
    ['Your verification code is not available', 'Verification code'],
    ['Your verification code expires in 2026 minutes.', 'Verification code'],
    ['验证码有效时间为 1000 秒，请稍后重试。', '登录验证'],
    ['点击链接验证：https://example.com/verify?code=482913', 'Verify your email'],
    ['Your verification code has been sent to 482913@example.com.', 'Verification code'],
    ['Your verification code is below.\nDate: 2026-11-17\nTime: 16:50:00\nIP: 192.168.1.1', 'Verification code'],
    ['验证码：\n手机号：13800138000\n客服电话：80001234\n用户名：482913', '登录验证'],
    ['Verification code:\nHELLO\nPLEASE\nCLICK\nBELOW\nMINUTES', 'Verify account'],
    ['Steam Guard code\nRequest from California, United States\nNo code was generated.', 'Steam account'],
    ['验证码：12345678901234567890', '登录验证'],
    ['Verification code: ABCDEFGHIJKLMNOPQRSTUVWXYZ', 'Verify account'],
    ['校验码：\n482913\n739251', '登录验证'],
    ['编程课程：\nSAMPLE\nTOKEN\nCODE', '如何编写 JavaScript code'],
    ['PIN beautiful pictures to your boards today.', 'Design ideas'],
    ['OTC stocks are available from your broker.', 'Market newsletter'],
  ])('does not invent a code in %s', (text, subject) => {
    expect(recognizeVerification(message(text, subject))).toBeUndefined()
  })

  it('uses HTML-derived text for alphabetic codes when the plain part is a placeholder', () => {
    const mail = { ...message('请使用支持 HTML 的客户端查看', '您的 Steam 帐户：来自新电脑的访问'), verificationText: '此处是您访问帐户所需的 Steam 令牌验证码：\n请求来自\nCalifornia, 美国\nYFRDP', read: true }
    const code = recognizeVerification(mail)!
    expect(code.value).toBe('YFRDP')
    expect(code.expiresAt).toBe(Date.parse(mail.receivedAt) + 300_000)
    expect(code.expirySource).toBe('default')
  })
  it('retains an explicit expiry for alphabetic and grouped codes', () => {
    const mail = message('验证码：YFRDP\n有效时间为 10 分钟')
    expect(recognizeVerification(mail)?.expiresAt).toBe(Date.parse(mail.receivedAt) + 600_000)
  })
  it('supports an implicit verification subject only for a standalone code', () => {
    expect(recognizeVerification(message('482913', '请验证您的电子邮箱'))?.value).toBe('482913')
    expect(recognizeVerification(message('YFRDP', '登录验证'))?.value).toBe('YFRDP')
    expect(recognizeVerification(message('您的订单 482913 已发货', '登录验证'))).toBeUndefined()
  })
  it('does not prefer greeting words over the actual code', () => {
    expect(recognizeVerification(message('Greetings\n您的登录验证码：YFRDP', 'Verification code'))?.value).toBe('YFRDP')
    expect(recognizeVerification(message('12345678，\n此处是您访问账户所需的 Steam 令牌验证码：\nCalifornia, 美国\nYFRDP', 'Steam 来自新电脑的访问'))?.value).toBe('YFRDP')
  })
  it('does not extend a code life when normalizing grouped digits', () => {
    const mail = message('验证码：123-456\n有效时间为 0 分钟')
    expect(recognizeVerification(mail)?.expiresAt).toBe(Date.parse(mail.receivedAt))
  })
  it('limits ambiguous repeated labels rather than scanning unbounded candidates', () => {
    expect(recognizeVerification(message('Verification code\n'.repeat(10000) + '482913'))).toBeUndefined()
  })
  it('finds a standalone card after a long HTML introduction when the subject is explicit', () => {
    expect(recognizeVerification(message('登录说明与设备安全提醒。'.repeat(80) + '\n\nYFRDP\n\n请勿转发。', 'Your verification code'))?.value).toBe('YFRDP')
  })
  it('keeps a valid code near the end of a large unrelated body without scanning arbitrary tokens', () => {
    expect(recognizeVerification(message('普通正文说明。'.repeat(10000) + '\n验证码：482913', '通知'))?.value).toBe('482913')
  })
  it.each([
    ['有效期为十分钟', 600_000], ['有效期为半个小时', 1_800_000], ['请在十五分钟内使用', 900_000],
    ['有效时间为两小时', 7_200_000], ['有效期为三十秒', 30_000],
    ['This code expires after 15 minutes.', 900_000], ['Valid for the next ten minutes', 600_000],
    ['Valid for half an hour', 1_800_000], ['Please use this code within 5 minutes', 300_000],
  ])('understands validity written as %s', (validity, duration) => {
    const mail = message(`验证码：YFRDP\n${validity}`)
    expect(recognizeVerification(mail)?.expiresAt).toBe(Date.parse(mail.receivedAt) + duration)
    expect(recognizeVerification(mail)?.expirySource).toBe('message')
  })
})
