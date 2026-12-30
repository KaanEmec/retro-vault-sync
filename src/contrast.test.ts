// The colours of app.css against each other, in light and dark. Text needs 4.5 to 1, and marks,
// the edge of a field and the ring around the focus need 3 to 1.

import css from './app.css?raw'

type Colour = [number, number, number]

const channels = (hex: string) => {
  const long = hex.length === 4 ? hex.replace(/\w/g, '$&$&') : hex
  return [1, 3, 5].map((at) => parseInt(long.slice(at, at + 2), 16)) as Colour
}
/** `color-mix(in srgb, one share%, other)`. */
const mix = (one: Colour, share: number, other: Colour) =>
  one.map((value, i) => (value * share + other[i]! * (100 - share)) / 100) as Colour

function luminance(colour: Colour) {
  const [r, g, b] = colour.map((value) => {
    const part = value / 255
    return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4
  }) as Colour
  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}
function contrast(one: Colour, other: Colour) {
  const [dark, light] = [luminance(one), luminance(other)].sort((a, b) => a - b) as [number, number]
  return (light + 0.05) / (dark + 0.05)
}

describe.each(['light', 'dark'])('in %s', (theme) => {
  const tokens: Record<string, Colour> = {}
  for (const [, name, light, dark] of css.matchAll(/--([\w-]+): light-dark\((#\w+), (#\w+)\)/g)) {
    tokens[name!] = channels(theme === 'light' ? light! : dark!)
  }
  const token = (name: string) => tokens[name]!
  const on = (name: string, share: number) => mix(token(name), share, token('bg'))
  const grounds: Record<string, Colour> = {
    ...Object.fromEntries(['bg', 'bar', 'raised', 'soft'].map((name) => [name, token(name)])),
    tint: on('accent', 11),
    'focused row': on('accent', 15),
  }
  const inks = ['text', 'muted', 'accent', 'good', 'warn', 'bad', 'info']
  const tooWeak = (names: string[], where: Record<string, Colour>, least: number) =>
    names.flatMap((name) =>
      Object.entries(where)
        .filter(([, ground]) => contrast(token(name), ground) < least)
        .map(([ground, colour]) => `${name} on ${ground}: ${contrast(token(name), colour)}`),
    )

  test('text can be read on every ground', () => {
    expect(tooWeak(inks, grounds, 4.5)).toEqual([])
    expect(tooWeak(['on-accent'], { accent: token('accent') }, 4.5)).toEqual([])
  })

  test('notices can be read in their own colour', () => {
    for (const tone of ['accent', 'good', 'warn', 'bad']) {
      expect(tooWeak([tone, 'text', 'muted', 'accent'], { [tone]: on(tone, 7) }, 4.5)).toEqual([])
    }
  })

  test('system and genre marks can be read', () => {
    for (let i = 0; i < 6; i++) {
      expect(tooWeak([`mark-${i}`], { itself: on(`mark-${i}`, 12) }, 4.5)).toEqual([])
    }
  })

  test('media marks, fields and the focus ring can be seen', () => {
    expect(tooWeak(['present', 'absent', 'accent'], grounds, 3)).toEqual([])
    expect(tooWeak(['field'], { bg: token('bg'), raised: token('raised') }, 3)).toEqual([])
  })
})
