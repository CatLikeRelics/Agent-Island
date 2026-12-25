/** Mail can open web pages, never local files or application command protocols. */
export function mailWebUrl(value: unknown): string | undefined {
  if (typeof value !== 'string' || value.length > 16384 || /[\u0000-\u001f\u007f]/.test(value)) return undefined
  const text = value.trim()
  const candidate = text.startsWith('//') ? `https:${text}` : /^www\./i.test(text) ? `https://${text}` : text
  try {
    const url = new URL(candidate)
    if (!['http:', 'https:'].includes(url.protocol) || !url.hostname || url.username || url.password) return undefined
    return url.href
  } catch { return undefined }
}

export interface MailTextPart { text: string; url?: string }
export function mailTextParts(text: string): MailTextPart[] {
  const parts: MailTextPart[] = []
  let end = 0
  for (const match of text.matchAll(/(?:https?:\/\/|www\.)[^\s<>"'`，。！？；：、（）【】]+/gi)) {
    let label = match[0].replace(/[.,!?;:\]}]+$/, '')
    if (label.length > 16384) continue
    let extraClosing = (label.match(/\)/g)?.length ?? 0) - (label.match(/\(/g)?.length ?? 0)
    while (label.endsWith(')') && extraClosing-- > 0) label = label.slice(0, -1)
    const url = mailWebUrl(label)
    if (!url) continue
    if (match.index! > end) parts.push({ text: text.slice(end, match.index) })
    parts.push({ text: label, url }); end = match.index! + label.length
  }
  if (end < text.length) parts.push({ text: text.slice(end) })
  return parts
}
