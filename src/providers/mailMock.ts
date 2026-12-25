import type { MailAccount, MailDemo, MailMessage } from '../types/mail'

export function createMailAccounts(): MailAccount[] {
  return [
    { id: 'work', name: '工作邮箱', email: 'work@example.com', host: 'imap.example.com', port: 993, security: 'TLS', username: 'work@example.com', status: 'ready' },
    { id: 'personal', name: '个人邮箱', email: 'me@example.com', host: 'imap.example.com', port: 993, security: 'TLS', username: 'me@example.com', status: 'error' },
  ]
}

export function createMailMessages(scenario: MailDemo, now: number): MailMessage[] {
  if (scenario === 'empty') return []
  const messages: MailMessage[] = [
    { id: 'parcel', accountId: 'personal', sender: '快递助手', senderAddress: 'parcel@example.com', subject: '您的快件已到达驿站', text: '你好，\n\n您的快件已到达社区驿站，请方便时前往领取。\n\n感谢您的使用。\n快递助手', receivedAt: new Date(now - 8 * 60_000).toISOString(), read: false },
    { id: 'design', accountId: 'work', sender: '设计组', senderAddress: 'design@example.com', subject: '周五评审材料已更新', text: '大家好，\n\n周五的评审材料已更新，请在会议前查看最新版本。\n\n会议时间：周五 14:00\n本次重点：交互流程、视觉细节与待确认事项。\n\n谢谢。\n设计组', receivedAt: new Date(now - 23 * 60_000).toISOString(), read: true },
    { id: 'weekly', accountId: 'work', sender: '产品周报', senderAddress: 'weekly@example.com', subject: '本周进展与待办', text: '本周进展\n\n邮箱交互设计已完成，欢迎体验验证码卡片和邮件阅读。\n\n下周待办\n继续精修界面，并在应用阶段接入真实数据。', receivedAt: new Date(now - 24 * 3_600_000).toISOString(), read: true },
  ]
  messages.find(message => message.id === 'weekly')!.html = '<!doctype html><html><head><style>body{margin:0;background:#f1f4f8}.card{max-width:560px;margin:20px auto;background:white;border-radius:12px;overflow:hidden}.heading{padding:24px;background:#294a68;color:white}h1{font-size:22px;margin:0}article{padding:24px}table{width:100%;border-collapse:collapse}td{padding:12px;border-bottom:1px solid #e8edf2}strong{color:#2d8060}</style></head><body><div class="card"><div class="heading"><h1>本周进展与待办</h1><p>产品周报 · Agent Island</p></div><article><p>大家好，</p><p>邮箱交互设计已完成，欢迎体验<strong>验证码卡片</strong>和邮件阅读。</p><table><tr><td>本周进展</td><td>邮箱交互设计已完成</td></tr><tr><td>下周待办</td><td>继续精修界面</td></tr></table><p>谢谢关注。</p></article></div></body></html>'
  if (scenario !== 'no-code') messages.unshift({
    id: 'login-code', accountId: 'work', sender: '账号中心', senderAddress: 'account@example.com', subject: '你的登录验证码',
    text: scenario === 'expiring' ? '你的登录验证码：482913\n\n验证码有效期为 20 秒，请勿向他人透露。' : '你的登录验证码：482913\n\n验证码在 5 分钟内有效，请勿向他人透露。',
    receivedAt: new Date(scenario === 'expired' ? now - 6 * 60_000 : scenario === 'expiring' ? now : now - 28_000).toISOString(), read: false,
  })
  if (scenario === 'multiple') messages.unshift({ id: 'personal-code', accountId: 'personal', sender: '安全中心', senderAddress: 'security@example.com', subject: 'Verification code', text: 'Your verification code: A8F2K4\n\nThis code is valid for 10 minutes.', receivedAt: new Date(now - 5000).toISOString(), read: false })
  return messages
}
