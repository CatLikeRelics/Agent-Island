// Recognition uses message text only. Codes are never fetched from a link or executed.
const label = [
  '验证码|校验码|动态码|安全(?:码|代码)|登录码|登陆码|认证码|授权码|确认码|验证(?:代码|口令)|一次性(?:密码|代码|口令)|临时(?:密码|口令)|动态(?:密码|口令)',
  '\\b(?:verification|security|authentication|auth|confirmation|login|log[ -]?in|sign[ -]?in|access|email|e-mail|one[ -]?time)[\\s-]+(?:verification[\\s-]+)?code\\b',
  '\\b(?:one[ -]?time|temporary|login)[ -]+(?:password|passcode)\\b|\\b(?:OTP|OTC|PIN(?:[ -]+code)?|passcode|2FA[ -]+code|MFA[ -]+code)\\b|\\bSteam[ -]+Guard[ -]+code\\b',
  '認証コード|確認コード|ワンタイム(?:パスワード|コード)|인증(?:번호|코드)|일회용[ ]*(?:비밀번호|코드)',
  'код\\s+(?:подтверждения|безопасности)|c[oó]digo\\s+de\\s+(?:verificaci[oó]n|seguridad|acceso|verifica[cç][aã]o)|code\\s+de\\s+(?:v[ée]rification|s[ée]curit[ée])|(?:best[aä]tigungs|sicherheits|anmelde)code|codice\\s+di\\s+(?:verifica|sicurezza)',
].join('|')
const authContext = /验证|登录|登陆|认证|安全码|重置密码|一次性|verify|verification|sign[ -]?in|log[ -]?in|authentication|password[ -]?reset|Steam[ -]+Guard|認証|인증/i
const ordinaryWords = new Set(('is are for the to and or as an at in on by it be has been will should you need note following dear greetings hello continue proceed your yours this that code codes passcode password verification security authentication account steam guard login signin sign enter please click here link verify confirm request access device computer from with below above valid validity expire expires expiry expired minute minutes second seconds hours hour available unavailable failed failure error unable generated generate thanks thank regards sincerely support welcome message reset email mail team help copy copied view using use used user name username number token example sample test demo none null undefined false true today tomorrow est votre cette voici pour dans ist bitte hier gültig leur securitycode').split(' '))
const wrappers = /^[\s\[\](){}<>「」『』【】“”"'|│┃║┆┊*_`~:：,，.。!！?？+=─━═-]*$/u
const filler = /^[\s:：,，.。!！?？=<>\[\](){}「」『』【】“”"'*_`~|\-]*(?:(?:is|are|为|是|如下|号码为|代码为|は|です|은|는|est|es|ist|é|è|your|yours|the|您(?:的)?|你(?:的)?|该|此)[\s:：,，.。!！?？=<>\[\](){}「」『』【】“”"'*_`~|\-]*)*$/iu

interface Span { start: number; end: number }
interface Label extends Span { standaloneOnly?: boolean; weak?: boolean }
interface Candidate extends Span { value: string; score: number; standalone: boolean }

export function normalizeVerificationText(text: string): string {
  return text.normalize('NFKC').replace(/[\u200B-\u200F\u2060\u2066-\u2069\uFEFF]/g, '').replace(/\r\n?/g, '\n')
    .replace(/[٠-٩۰-۹]/g, digit => String(digit.charCodeAt(0) - (digit >= '۰' ? 0x6f0 : 0x660)))
}

function spans(text: string, pattern: RegExp): Span[] {
  return [...text.matchAll(pattern)].map(match => ({ start: match.index!, end: match.index! + match[0].length }))
}

/** A code needs an authentication label as well as a plausible shape/context. */
export function findVerificationCode(content: string): string | undefined {
  const labels: Label[] = spans(content, new RegExp(label, 'gi')).filter(span => !/^(?:PIN|OTC)$/i.test(content.slice(span.start, span.end)) || authContext.test(content) || /^\s*[:：=]/.test(content.slice(span.end)))
  // A bare "code" is useful in login mail, but not in newsletters about programming.
  if (authContext.test(content)) {
    for (const span of spans(content, /\bcode\b/gi)) {
      if (!labels.some(other => span.start >= other.start && span.end <= other.end)) labels.push({ ...span, weak: true })
      if (labels.length > 64) return undefined
    }
  }
  // Some providers put only a login/verification heading and a standalone code.
  const subjectEnd = content.indexOf('\n')
  if (!labels.length && subjectEnd > 0 && authContext.test(content.slice(0, subjectEnd))) labels.push({ start: 0, end: subjectEnd, standaloneOnly: true })
  if (!labels.length) return undefined
  if (labels.length > 64) return undefined
  const reach = (span: Label) => !span.weak && span.end <= subjectEnd ? 4096 : 280
  const nearLabel = (start: number, end: number) => labels.some(span => end >= span.start - 280 && start <= span.end + reach(span))
  // Scan only the relevant text around labels. A subject label gets a larger
  // range because HTML headers and introductory paragraphs can precede a card.
  const regions: Span[] = []
  for (const span of labels.map(span => ({ start: Math.max(0, span.start - 312), end: Math.min(content.length, span.end + reach(span) + 32) })).sort((a, b) => a.start - b.start)) {
    const last = regions[regions.length - 1]
    if (last && span.start <= last.end) last.end = Math.max(last.end, span.end)
    else regions.push(span)
  }
  const failed = /(?:验证码|安全码|verification code|security code|OTP|passcode).{0,20}(?:发送失败|未生成|无法生成|not available|not generated|unavailable)|(?:failed|unable) to (?:send|generate).{0,20}(?:code|OTP)/i
  if (failed.test(content)) return undefined

  const excluded = [
    ...labels,
    ...spans(content, /(?:https?:\/\/|www\.)[^\s<>]+|[\w.+-]+@[\w.-]+\.[a-z]{2,}/gi),
    ...spans(content, /\b\d{4}[-/]\d{1,2}[-/]\d{1,2}\b|\b\d{1,2}:\d{2}(?::\d{2})?\b|\b(?:\d{1,3}\.){3}\d{1,3}\b/g),
  ].filter(span => nearLabel(span.start, span.end))
  const candidates: Candidate[] = []
  // Groups may be separated visually, including a single character per table cell.
  const patterns = [/[A-Za-z0-9]+/g, ...[1, 2, 3].map(groups => new RegExp(`(?=([A-Za-z0-9]{2,6}(?:[ \\t|│┃║┆┊-]+[A-Za-z0-9]{2,6}){${groups}}))`, 'g')), /(?=([A-Za-z0-9](?:[\s|│┃║┆┊-]+[A-Za-z0-9]){3,11}))/g, /(?=([A-Za-z0-9][A-Za-z0-9!@#$%^&*_=+?-]{3,15}))/g]
  for (const region of regions) for (const pattern of patterns) for (const match of content.slice(region.start, region.end).matchAll(pattern)) {
    const raw = match[1] ?? match[0], start = region.start + match.index!, end = start + raw.length
    if (!nearLabel(start, end)) continue
    if (/[A-Za-z0-9_@#$%^&+=]/.test(content[start - 1] ?? '') || /[A-Za-z0-9_@#$%^&+=]/.test(content[end] ?? '')) continue
    if (excluded.some(span => start < span.end && end > span.start)) continue
    const compact = raw.replace(/[\s|│┃║┆┊-]/g, ''), numeric = /^\d+$/.test(compact), alphabetic = /^[A-Za-z]+$/.test(compact), special = /[^A-Za-z0-9\s|│┃║┆┊-]/.test(raw)
    if (compact.length < (numeric ? 3 : 4) || compact.length > (numeric ? 12 : 16)) continue
    const parts = raw.split(/[\s|│┃║┆┊-]+/)
    if (parts.some(part => ordinaryWords.has(part.toLowerCase())) || ordinaryWords.has(compact.toLowerCase())) continue
    const lineStart = content.lastIndexOf('\n', start - 1) + 1, nextLine = content.indexOf('\n', end), lineEnd = nextLine < 0 ? content.length : nextLine
    const prefix = content.slice(lineStart, start), suffix = content.slice(end, lineEnd)
    if (/(?:订单(?:号|编号)?|快递(?:单号)?|物流(?:单号)?|追踪(?:号)?|发票(?:号)?|编号|账号|账户|用户名|电话|手机(?:号)?|客服(?:电话)?|服务热线|IP(?:地址)?|order(?:\s+(?:id|number))?|tracking(?:\s+(?:id|number))?|invoice|reference|phone|mobile|username|account(?:\s+name)?|IP(?:\s+address)?)\s*[:：=#]?\s*$/i.test(prefix)) continue
    if (/(?:示例|样例|旧(?:的)?(?:验证码|安全码)?|已过期|example|sample|previous|old|expired)\s*(?:code|验证码)?\s*[:：=]?\s*$/i.test(prefix)) continue
    if (/^\s*(?:秒钟?|分钟|小时|seconds?|secs?|minutes?|mins?|hours?|hrs?)(?![A-Za-z])/i.test(suffix)) continue
    const standalone = wrappers.test(prefix) && wrappers.test(suffix.replace(/\[\d{1,3}\]/g, ''))
    let score = -Infinity
    for (const span of labels) {
      const after = start >= span.end, before = end <= span.start
      if (!after && !before) continue
      const gap = after ? content.slice(span.end, start) : content.slice(end, span.start)
      const distance = gap.length
      if (distance > 280 && !(after && standalone && distance <= reach(span))) continue
      const adjacent = distance <= 60 && filler.test(gap)
      if ((special || compact.length > (numeric ? 10 : 12)) && !adjacent) continue
      if (special && !/[A-Za-z]/.test(raw)) continue
      if (span.standaloneOnly && (!standalone || compact.length < 4)) continue
      if (span.weak && alphabetic && !standalone && !/[:：=]|\bis\b|\bare\b/i.test(gap) && !/^[A-Z]+$/.test(compact)) continue
      if (alphabetic && before && !standalone && !/(?:\bis\b|\bare\b|是|为)/i.test(gap)) continue
      if (alphabetic && after && parts.length > 1 && !standalone && !/^[A-Z\s-]+$/.test(raw) && !/[:：=]/.test(gap)) continue
      // Three-digit codes need an explicit adjacent label, never a loose fallback.
      if (numeric && compact.length === 3 && !adjacent) continue
      if (adjacent) score = Math.max(score, 120 - distance / 10 - (alphabetic && gap.includes('\n') && !/^[A-Z\s-]+$/.test(raw) ? 45 : 0))
      else if (standalone) score = Math.max(score, 85 - Math.min(distance, 280) / 15 + (after ? 6 : 0))
      else if (!alphabetic && distance <= 70 && !gap.includes('\n')) score = Math.max(score, 65 - distance / 5)
    }
    if (!Number.isFinite(score)) continue
    // Prefer the complete grouped code over its individual tokens.
    if (parts.length > 1) score += 18 + parts.length * 2
    if (compact.length >= 4 && compact.length <= 8) score += 4
    const value = numeric || parts.every(part => part.length === 1) ? compact : raw.replace(/[\s|│┃║┆┊]/g, '')
    candidates.push({ start, end, value, score, standalone })
  }
  const ranked = candidates.sort((a, b) => b.score - a.score)
  const best = ranked[0]
  if (!best) return undefined
  const alternative = ranked.find(candidate => candidate.value !== best.value && (candidate.end <= best.start || candidate.start >= best.end))
  if (alternative && best.score - alternative.score < 4) return undefined
  if (best.standalone && ranked.some(candidate => candidate.value !== best.value && candidate.standalone && (candidate.end <= best.start || candidate.start >= best.end) && wrappers.test(content.slice(Math.min(candidate.end, best.end), Math.max(candidate.start, best.start))))) return undefined
  return best.value
}
