import { describe, expect, it } from 'vitest'
import { memoWebUrl } from '../src/utils/memoLinks'

describe('memoWebUrl', () => {
  it('normalizes web URLs and accepts domains without a scheme', () => {
    expect(memoWebUrl(' example.com/notes?q=demo#top ')).toBe('https://example.com/notes?q=demo#top')
    expect(memoWebUrl('localhost:8080/test')).toBe('https://localhost:8080/test')
    expect(memoWebUrl('http://example.com:8090/')).toBe('http://example.com:8090/')
    expect(memoWebUrl('例子.测试/说明')).toBe('https://xn--fsqu00a.xn--0zwm56d/%E8%AF%B4%E6%98%8E')
  })

  it.each(['javascript:alert(1)', 'file:///C:/temp/example', 'ms-settings:about', 'https://user:password@example.com', '/local/a', 'bad example.com', 'test\u0000.example.com'])('rejects %s', value => {
    expect(memoWebUrl(value)).toBeUndefined()
  })
})
