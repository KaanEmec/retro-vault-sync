// The short mark and colour of a system. Names come from the engine.

/** `short name | colour`, one of the six `--mark-*` colours. Related systems share one. */
const marks: Record<string, [string, number]> = {
  psx: ['PS1', 0],
  ps2: ['PS2', 0],
  ps3: ['PS3', 0],
  psp: ['PSP', 0],
  psvita: ['VITA', 0],
  gba: ['GBA', 1],
  nds: ['NDS', 1],
  n3ds: ['3DS', 1],
  pokemini: ['MINI', 1],
  virtualboy: ['VB', 1],
  nes: ['NES', 2],
  fds: ['FDS', 2],
  snes: ['SNES', 2],
  n64: ['N64', 2],
  gc: ['GC', 2],
  wii: ['WII', 2],
  wiiu: ['WIIU', 2],
  switch: ['NSW', 2],
  'sg-1000': ['SG', 3],
  mastersystem: ['SMS', 3],
  gamegear: ['GG', 3],
  megadrive: ['MD', 3],
  sega32x: ['32X', 3],
  megacd: ['MCD', 3],
  segacd: ['SCD', 3],
  saturn: ['SAT', 3],
  dreamcast: ['DC', 3],
  gb: ['GB', 4],
  gbc: ['GBC', 4],
  gameandwatch: ['G&W', 4],
  arcade: ['ARC', 5],
  mame: ['MAME', 5],
  fbneo: ['FBN', 5],
  neogeo: ['NEO', 5],
  neogeocd: ['NCD', 5],
  ngp: ['NGP', 5],
  ngpc: ['NGPC', 5],
  pcengine: ['PCE', 1],
  pcenginecd: ['PCCD', 1],
  supergrafx: ['SGX', 1],
  atari2600: ['2600', 5],
  atari5200: ['5200', 5],
  atari7800: ['7800', 5],
  atarilynx: ['LYNX', 5],
  atarijaguar: ['JAG', 5],
  atarist: ['ST', 5],
  wonderswan: ['WS', 4],
  wonderswancolor: ['WSC', 4],
  zxspectrum: ['ZX', 4],
  amstradcpc: ['CPC', 4],
  scummvm: ['SCVM', 4],
}

export interface Mark {
  short: string
  colour: number
}

const discs = new Set(
  '3do amigacd32 cdimono1 dreamcast gc megacd neogeocd pcenginecd pcfx ps2 ps3 psp psx saturn segacd wii wiiu xbox xbox360'.split(
    ' ',
  ),
)
/** Whether the art of a system's games shows a disc and not a cartridge. */
export const usesDiscs = (id: string) => discs.has(id)

/** A system without an entry gets the start of its id and a colour that stays the same. */
export function systemMark(id: string): Mark {
  const known = marks[id]
  if (known) return { short: known[0], colour: known[1] }
  const sum = [...id].reduce((sum, letter) => sum + letter.charCodeAt(0), 0)
  return { short: id.slice(0, 4).toUpperCase(), colour: sum % 6 }
}
