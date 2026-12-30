// Genre names of launchers, scrapers and game databases (catver.ini, libretro-database) mapped
// to Lumen's genre marks.

import type { IconName } from './icons'

export interface GenreMark {
  name: string
  icon: IconName
  colour: number
}

/** The words after the icon and colour are looked for at the start of a word, first row first. */
const table: [name: string, icon: IconName, colour: number, words: string][] = [
  ['Platformer', 'planet', 5, 'platform|jump|climb'],
  ['Shooter', 'target', 2, 'shoot|shmup|fps|run and gun|light ?gun'],
  ['RPG', 'gem', 1, 'rpg|role|jrpg'],
  ['Strategy', 'stack', 0, 'strateg|tactic|rts|simulat|build'],
  [
    'Puzzle',
    'grid',
    1,
    'puzzle|board|logic|quiz|card|trivia|casino|gambl|mahjong|tabletop|slot|pachi',
  ],
  ['Racing', 'flag', 3, 'rac(e|ing)|driving'],
  [
    'Sports',
    'ball',
    0,
    'sport|football|soccer|golf|tennis|basketball|baseball|hockey|pinball|fishing|hunting',
  ],
  ['Mystery', 'moon', 1, 'myster|horror|detective'],
  ['Adventure', 'mountain', 4, 'adventure|visual novel|point.and.click'],
  ['Action', 'bolt', 2, 'action|fight|beat|hack and slash|brawl|maze|ball & paddle|breakout'],
]
/** Suggestions for a genre field, by name. */
export const genreNames = table.map(([name]) => name).sort()

const patterns = table.map(
  ([name, icon, colour, words]) =>
    [new RegExp(`\\b(${words})`, 'i'), { name, icon, colour }] as const,
)

/** `null` for a genre that isn't known. Show its own text then. */
export function genreMark(genre: string): GenreMark | null {
  // The first of several genres counts most.
  for (const part of [genre.split(/[;,/]/)[0]!, genre]) {
    const found = patterns.find(([pattern]) => pattern.test(part))
    if (found) return found[1]
  }
  return null
}
