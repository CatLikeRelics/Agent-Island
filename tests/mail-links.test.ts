import { describe, expect, it } from 'vitest'
import { mailTextParts, mailWebUrl } from '../src/utils/mailLinks'
import { readFileSync } from 'node:fs'
import { createHash } from 'node:crypto'
import { MAIL_LINK_BRIDGE_HASH } from '../src/utils/mailHtml'

describe('mail web links', () => {
  it('keeps the packaged CSP synchronized with the trusted frame bridge', () => {
    const source = readFileSync(new URL('../src/utils/mailLinkBridge.js', import.meta.url), 'utf8').replace(/\r\n?/g, '\n')
    const config = JSON.parse(readFileSync(new URL('../src-tauri/tauri.conf.json', import.meta.url), 'utf8'))
    expect(MAIL_LINK_BRIDGE_HASH).toBe(`sha256-${createHash('sha256').update(source).digest('base64')}`)
    expect(config.app.security.csp).toContain(`'sha256-${createHash('sha256').update(source).digest('base64')}'`)
  })
  it('accepts HTTP/HTTPS and normalizes common mail URLs', () => {
    expect(mailWebUrl(' HTTPS://Example.com/path?a=1&b=2#part ')).toBe('https://example.com/path?a=1&b=2#part')
    expect(mailWebUrl('//example.com/help')).toBe('https://example.com/help')
    expect(mailWebUrl('www.example.com')).toBe('https://www.example.com/')
    expect(mailWebUrl('http://example.com:8080')).toBe('http://example.com:8080/')
  })
  it.each(['javascript:alert(1)', 'data:text/html,test', 'file:///C:/test.exe', 'ms-settings:test', 'mailto:test@example.com', 'https://user:pass@example.com', 'https://example.com/\ntest', 'https://example.com/\0test', 'invalid', null, {}])('rejects non-web and malformed targets: %s', value => {
    expect(mailWebUrl(value)).toBeUndefined()
  })
  it('linkifies plain text without swallowing punctuation or changing the source', () => {
    const text = '查看：https://example.com/help?a=1&b=2。\n备用 www.example.com，或 (http://example.com/page).'
    const parts = mailTextParts(text)
    expect(parts.map(part => part.text).join('')).toBe(text)
    expect(parts.filter(part => part.url).map(part => part.url)).toEqual(['https://example.com/help?a=1&b=2', 'https://www.example.com/', 'http://example.com/page'])
  })
  it('preserves balanced parentheses within URLs', () => {
    const parts = mailTextParts('Read (https://example.com/wiki/Test_(example)).')
    expect(parts.filter(part => part.url).map(part => part.url)).toEqual(['https://example.com/wiki/Test_(example)'])
  })
  it('keeps unsafe or oversized text as plain text', () => {
    const text = 'javascript:alert(1)\nhttps://user:pass@example.com\nhttps://example.com/' + 'a'.repeat(20000)
    expect(mailTextParts(text)).toEqual([{ text }])
    expect(mailTextParts('')).toEqual([])
  })
})
