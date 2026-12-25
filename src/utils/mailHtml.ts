import DOMPurify from 'dompurify'
import type { MailMessage } from '../types/mail'
import { mailWebUrl } from './mailLinks'

interface MailLinkBridge { code: string; channel: string; parentOrigin: string }
export const MAIL_LINK_BRIDGE_HASH = 'sha256-+Eagz1i19ZBJwM8EaX2M33PV3X1f6OQZXaoyBfhUsk8='

/** Only the isolated mail frame receives this document, never the application DOM. */
export function mailHtmlDocument(message: MailMessage, loadRemoteImages = false, scale = 100, bridge?: MailLinkBridge) {
  const clean = DOMPurify.sanitize(message.html ?? '', {
    WHOLE_DOCUMENT: true,
    USE_PROFILES: { html: true },
    ADD_TAGS: ['style'],
    FORBID_TAGS: ['script', 'iframe', 'object', 'embed', 'form', 'input', 'button', 'select', 'textarea', 'meta', 'base', 'link', 'video', 'audio', 'source'],
    FORBID_ATTR: ['srcset', 'ping', 'action', 'formaction', 'autofocus', 'background'],
  })
  const document = new DOMParser().parseFromString(clean, 'text/html')
  let hasRemoteImages = /(?:url\s*\(\s*['"]?\s*(?:https?:)?\/\/)/i.test(clean)
  for (const image of document.querySelectorAll('img')) {
    const source = image.getAttribute('src') ?? ''
    let embedded = source
    if (/^cid:/i.test(source)) {
      let id = source.slice(4).replace(/^<|>$/g, '')
      try { id = decodeURIComponent(id) } catch { /* Keep literal Content-ID. */ }
      embedded = message.inlineImages?.[id] ?? ''
    }
    if (/^data:image\/(?:png|jpeg|gif|webp);base64,[a-z0-9+/=\s]+$/i.test(embedded)) image.setAttribute('src', embedded)
    else if (/^(?:https?:)?\/\//i.test(source)) {
      hasRemoteImages = true
      if (loadRemoteImages) image.setAttribute('src', source.startsWith('//') ? `https:${source}` : source)
      else image.removeAttribute('src')
    } else image.removeAttribute('src')
    image.setAttribute('referrerpolicy', 'no-referrer')
  }
  for (const link of document.querySelectorAll('a')) {
    const href = link.getAttribute('href')
    link.removeAttribute('data-mail-url'); link.removeAttribute('tabindex'); link.removeAttribute('role')
    link.removeAttribute('href'); link.removeAttribute('target')
    const url = mailWebUrl(href)
    if (url) {
      link.setAttribute('title', url)
      if (bridge) {
        link.setAttribute('data-mail-url', url); link.setAttribute('href', url)
        // Without the trusted handler, the sandbox blocks popups rather than navigating the mail frame.
        link.setAttribute('target', '_blank'); link.setAttribute('rel', 'noopener noreferrer')
      }
    } else if (href?.startsWith('#')) link.setAttribute('href', href)
  }
  const policy = document.createElement('meta')
  policy.httpEquiv = 'Content-Security-Policy'
  policy.content = `default-src 'none'; script-src ${bridge ? `'${MAIL_LINK_BRIDGE_HASH}'` : "'none'"}; style-src 'unsafe-inline'; img-src data:${loadRemoteImages ? ' https: http:' : ''}; font-src data:; base-uri 'none'; form-action 'none'`
  document.head.prepend(policy)
  document.documentElement.style.setProperty('zoom', String(Number.isFinite(scale) ? Math.min(3, Math.max(.5, scale / 100)) : 1))
  const defaults = document.createElement('style')
  defaults.textContent = 'html{color-scheme:light}body{margin:16px;color:#202428;background:#fff;font:14px/1.6 "Segoe UI","Microsoft YaHei UI",sans-serif;overflow-wrap:anywhere}img{max-width:100%;height:auto}a{color:#386bc0;text-decoration:underline}a[data-mail-url]{cursor:pointer}a[data-mail-url]:focus-visible{outline:2px solid currentColor;outline-offset:3px}table{max-width:100%}'
  policy.after(defaults)
  if (bridge) {
    const script = document.createElement('script')
    script.textContent = bridge.code.replace(/\r\n?/g, '\n'); script.dataset.channel = bridge.channel
    script.dataset.parentOrigin = bridge.parentOrigin === 'null' ? '*' : bridge.parentOrigin
    // Register clicks before the body becomes visible, even in a large HTML email.
    document.head.append(script)
  }
  return { source: '<!doctype html>' + document.documentElement.outerHTML, hasRemoteImages }
}
