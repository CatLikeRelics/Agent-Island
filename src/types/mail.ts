export type MailDemo = 'normal' | 'multiple' | 'no-code' | 'expired' | 'expiring' | 'empty'
export type MailReadFilter = 'all' | 'unread' | 'read'
export type MailSecurity = 'TLS' | 'STARTTLS'
export type MailConnectionStatus = 'ready' | 'error' | 'unchecked'

export interface MailAccount {
  id: string
  name: string
  email: string
  host: string
  port: number
  security: MailSecurity
  username: string
  status: MailConnectionStatus
}

export interface MailMessage {
  id: string
  accountId: string
  sender: string
  senderAddress: string
  subject: string
  text: string
  verificationText?: string
  html?: string
  inlineImages?: Record<string, string>
  receivedAt: string
  read: boolean
}

export interface VerificationCode {
  messageId: string
  accountId: string
  value: string
  expiresAt: number
  receivedAt: number
  expirySource: 'message' | 'default'
}
