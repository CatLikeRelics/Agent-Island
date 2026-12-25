import type { MailMessage, VerificationCode } from '../types/mail'
import { findVerificationCode, normalizeVerificationText } from './verification'

const durationNumber = '(?:\\d+(?:\\.\\d+)?|[零〇一二两三四五六七八九十百半]+|one|two|three|four|five|six|seven|eight|nine|ten|fifteen|twenty|thirty|sixty|half(?:\\s+an?)?|an?)'
const durationUnit = '(秒钟?|seconds?|secs?|分钟|分|minutes?|mins?|小时|hours?|hrs?)'
const expiryAfter = new RegExp('(?:有效(?:期|时间|时长)(?:为|是)?|valid for(?: the next)?|expires? (?:in|within|after)|(?:use|enter)(?:.{0,30}?)within)\\s*[:：]?\\s*(' + durationNumber + ')\\s*(?:个)?\\s*' + durationUnit, 'i')
const expiryBefore = new RegExp('(' + durationNumber + ')\\s*(?:个)?\\s*' + durationUnit + '\\s*(?:(?:内)?\\s*(?:有效|使用|完成验证|valid)|后\\s*(?:失效|过期))', 'i')
function durationValue(text: string): number {
  if (/^\d/.test(text)) return Number(text)
  const english: Record<string, number> = { one: 1, two: 2, three: 3, four: 4, five: 5, six: 6, seven: 7, eight: 8, nine: 9, ten: 10, fifteen: 15, twenty: 20, thirty: 30, sixty: 60, a: 1, an: 1 }
  if (/^half/i.test(text) || text === '半') return .5
  if (english[text.toLowerCase()] !== undefined) return english[text.toLowerCase()]!
  const digits: Record<string, number> = { 零: 0, 〇: 0, 一: 1, 二: 2, 两: 2, 三: 3, 四: 4, 五: 5, 六: 6, 七: 7, 八: 8, 九: 9 }
  let total = 0, current = 0
  for (const char of text) {
    if (char === '十' || char === '百') { total += (current || 1) * (char === '十' ? 10 : 100); current = 0 }
    else if (digits[char] !== undefined) current = current * 10 + digits[char]!
    else return NaN
  }
  return total + current
}

export function recognizeVerification(message: MailMessage): VerificationCode | undefined {
  const alternatives = [message.verificationText, message.text].filter((text): text is string => Boolean(text?.trim())).map(text => normalizeVerificationText(`${message.subject}\n${text}`))
  const matched = alternatives.map(content => ({ content, value: findVerificationCode(content) })).find(result => result.value)
  const value = matched?.value
  const content = matched ? [matched.content, ...alternatives.filter(text => text !== matched.content)].join('\n') : ''
  const receivedAt = Date.parse(message.receivedAt)
  if (!value || !Number.isFinite(receivedAt)) return undefined

  // The deadline is anchored to receipt, so parsing again never extends a code's life.
  let expiresAt = receivedAt + 5 * 60_000
  let expirySource: VerificationCode['expirySource'] = 'default'
  const absolute = content.match(/(?:有效至|截止时间?|valid until|expires? at)\s*[:：]?\s*(\d{4}[-/]\d{1,2}[-/]\d{1,2})[ T](\d{1,2}:\d{2}(?::\d{2})?)(Z|[+-]\d{2}:?\d{2})?/i)
  const duration = content.match(expiryAfter) ?? content.match(expiryBefore)
  if (absolute) {
    const [year, month, day] = absolute[1]!.split(/[-/]/)
    const time = absolute[2]!.split(':').map(part => part.padStart(2, '0')).join(':')
    const deadline = Date.parse(`${year}-${month!.padStart(2, '0')}-${day!.padStart(2, '0')}T${time}${absolute[3] ?? '+08:00'}`)
    if (Number.isFinite(deadline)) { expiresAt = deadline; expirySource = 'message' }
  } else if (duration) {
    const unit = duration[2]!.toLowerCase()
    const multiplier = /^(?:秒|sec)/.test(unit) ? 1000 : /^(?:小时|hour|hr)/.test(unit) ? 3_600_000 : 60_000
    const milliseconds = durationValue(duration[1]!) * multiplier
    if (Number.isFinite(milliseconds)) { expiresAt = receivedAt + milliseconds; expirySource = 'message' }
  }
  return { messageId: message.id, accountId: message.accountId, value, expiresAt, receivedAt, expirySource }
}

export function remainingTime(expiresAt: number, now: number): string {
  const seconds = Math.max(0, Math.ceil((expiresAt - now) / 1000))
  const minutes = Math.floor(seconds / 60)
  return `${String(minutes).padStart(2, '0')}:${String(seconds % 60).padStart(2, '0')}`
}

export function mailTime(receivedAt: string, now: number): string {
  const timestamp = Date.parse(receivedAt)
  if (!Number.isFinite(timestamp)) return '—'
  if (now - timestamp >= 0 && now - timestamp < 60_000) return '刚刚'
  return new Intl.DateTimeFormat('zh-CN', { timeZone: 'Asia/Shanghai', hour: '2-digit', minute: '2-digit', hour12: false }).format(timestamp)
}

export function mailDate(receivedAt: string): string {
  const date = new Date(receivedAt)
  return Number.isFinite(date.getTime()) ? new Intl.DateTimeFormat('zh-CN', { timeZone: 'Asia/Shanghai', month: 'long', day: 'numeric', hour: '2-digit', minute: '2-digit', hour12: false }).format(date) : '—'
}
