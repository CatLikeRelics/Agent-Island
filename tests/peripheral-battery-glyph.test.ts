import { h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'
import PeripheralBatteryGlyph from '../src/components/PeripheralBatteryGlyph.vue'

describe.each(['ring', 'segmented', 'percentage'] as const)('%s battery preview', styleMode => {
  const render = (percent: number | null, charging: boolean) =>
    renderToString(h(PeripheralBatteryGlyph, { styleMode, percent, charging, color: '#0EA5E9' }))

  it.each([0, 76, 100])('keeps the level and custom color when charging at %i%%', async percent => {
    const html = await render(percent, true)
    expect(html).toContain('class="battery-bolt"')
    expect(html).toContain(`aria-label="${percent}%，充电中"`)
    expect(html).toContain(`>${percent}${styleMode === 'percentage' ? '%' : ''}<`)
    expect(html).toMatch(styleMode === 'percentage' ? /style="color:#0EA5E9;?"[^>]*>\d+%/ : /fill="#0EA5E9" font-size="11"/)
    if (percent === 0 && styleMode !== 'percentage') {
      expect(html).not.toContain('stroke="#0EA5E9"') // An empty ring has no progress arc.
    } else {
      expect(html).toContain('stroke="#0EA5E9"')
    }
  })

  it('removes the mark after charging or losing the reading', async () => {
    for (const html of [await render(76, false), await render(null, true)]) {
      expect(html).not.toContain('battery-bolt')
      expect(html).not.toContain('充电中')
    }
  })
})
