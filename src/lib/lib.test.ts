import { bytes, count, folderName } from './format'
import { genreMark } from './genres'
import { systemMark } from './systems'
import { errorText, text } from './text'

test.each([
  [0, '0 B'],
  [262144, '256 KB'],
  [400556032, '382 MB'],
  [4305715200, '4.01 GB'],
])('%i bytes read as %s', (size, expected) => expect(bytes(size)).toBe(expected))

test('counts have a singular and separators', () => {
  expect(count(1, 'game')).toBe('1 game')
  expect(count(100000, 'game')).toBe('100,000 games')
})

test.each([
  ['Racing', 'Racing'],
  ['Role Playing Game', 'RPG'],
  ['Platform / Run & Jump', 'Platformer'],
  ["Shoot'em Up", 'Shooter'],
  ['Action; Adventure', 'Action'],
  ['Action-Adventure', 'Adventure'],
  ['Sports / Soccer', 'Sports'],
  ["Beat'em Up", 'Action'],
  // catver.ini
  ['Maze / Shooter Large', 'Action'],
  ['Ball & Paddle / Breakout', 'Action'],
  ['Climbing', 'Platformer'],
  ['Tabletop / Mahjong', 'Puzzle'],
  ['Casino / Cards', 'Puzzle'],
  ['Sports / Pinball', 'Sports'],
  ['Fighter / 2D * Mature *', 'Action'],
  // libretro-database
  ['Role-playing (RPG)', 'RPG'],
  ['Lightgun Shooter', 'Shooter'],
  ['Flight Simulator', 'Strategy'],
  ['Hunting and Fishing', 'Sports'],
  ['Gambling', 'Puzzle'],
  ['Trivia', 'Puzzle'],
])('the genre %s gets the mark %s', (genre, mark) => expect(genreMark(genre)?.name).toBe(mark))

test('an unknown genre has no mark', () => {
  expect(genreMark('Compilation')).toBeNull()
  expect(genreMark('Embrace')).toBeNull()
})

test('related systems share a colour, and an unlisted one still gets a mark', () => {
  expect(systemMark('psx')).toEqual({ short: 'PS1', colour: 0 })
  expect(systemMark('snes').colour).toBe(systemMark('nes').colour)
  expect(systemMark('vectrex')).toEqual(systemMark('vectrex'))
  expect(systemMark('vectrex').short).toBe('VECT')
})

test('an error has a title and keeps the reason of the engine', () => {
  expect(errorText({ kind: 'drive_offline', message: '/Volumes/Archive' })).toEqual({
    title: 'The drive is not connected',
    text: '/Volumes/Archive',
  })
  expect(errorText(new Error('odd')).text).toBe('odd')
})

/** All texts, with an example value for those that are functions. */
function allTexts(part: unknown): string[] {
  if (typeof part === 'string') return [part]
  if (typeof part === 'function') return [String(part('cover', 'cover', 'cover')), part.toString()]
  return Object.values(part as object).flatMap(allTexts)
}

test('the texts use the agreed words', () => {
  const words = allTexts(text).join('\n')
  for (const old of [/send to device/i, /add games/i, /cover grid/i, /\bplayable\b/i, /—/]) {
    expect(words).not.toMatch(old)
  }
})

test('the last folder of a path is its name, on Windows too', () => {
  expect(folderName('/Volumes/RETRO')).toBe('RETRO')
  expect(folderName('E:\\Handheld\\')).toBe('Handheld')
  expect(folderName('E:\\')).toBe('E:')
})
