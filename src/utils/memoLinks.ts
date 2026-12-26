import { mailWebUrl } from './mailLinks'

/** Memo links may omit the HTTPS prefix, but the stored destination is always a web URL. */
export function memoWebUrl(value: string): string | undefined {
  const webUrl = mailWebUrl(value)
  if (webUrl) return webUrl

  const text = value.trim()
  const bareAddress = /^(?:localhost|[^\s/@:?#\\]+\.[^\s/@:?#\\]+|\[[a-f0-9:]+\])(?::\d+)?(?:[/?#]|$)/i
  if (!bareAddress.test(text) || /[\u0000-\u0020\u007f]/.test(text)) return undefined
  return mailWebUrl(`https://${text}`)
}
