// Media and details for games I have, with Fill gaps: a first import brings three games without
// media; a second source with two of them, a new game, a cover and a description adds no game and
// no game file, only the missing cover and description, as the summary says.
//
// node media.mjs <app> <empty work folder with vault/>

import path from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { check, click, digests, files, pick, png, see, sha256, shown, stat, text, withApp, writeLibrary } from './driver.mjs'

const [app, work] = process.argv.slice(2)
const [first, second, vault] = ['first', 'second', 'vault'].map(name => path.join(work, name))
const list = (...games) => `<?xml version="1.0"?>\n<gameList>${games.map(([file, name, desc]) =>
  `<game><path>./${file}</path><name>${name}</name>${desc ? `<desc>${desc}</desc>` : ''}</game>`).join('')}</gameList>\n`
const DESCRIPTION = 'A kite over a small invented town.'
writeLibrary(first, {
  'ROMs/gba/Comet.gba': null,
  'ROMs/gba/Kite.gba': null,
  'ROMs/snes/Racer.sfc': null,
  'ES-DE/gamelists/gba/gamelist.xml': list(['Comet.gba', 'Comet'], ['Kite.gba', 'Kite']),
  'ES-DE/gamelists/snes/gamelist.xml': list(['Racer.sfc', 'Racer']),
})
writeLibrary(second, {
  'ROMs/gba/Comet.gba': null,
  'ROMs/gba/Kite.gba': null,
  'ROMs/gba/Lantern.gba': null,
  'ES-DE/gamelists/gba/gamelist.xml': list(['Comet.gba', 'Comet'], ['Kite.gba', 'Kite', DESCRIPTION], ['Lantern.gba', 'Lantern']),
  'ES-DE/downloaded_media/gba/covers/Comet.png': png(60, 80, [30, 60, 200]),
  'ES-DE/downloaded_media/gba/covers/Lantern.png': png(60, 80, [200, 200, 30]),
})
const sources = [digests(first), digests(second)]
let games, mediaBefore, summary
await withApp(app, async () => {
  await see('Bring your games together')
  await click('^Import my games')
  await pick('^Local folder', first, 'What do you want from first?')
  await pick('^Choose vault folder', vault)
  await click('^Start import$')
  await see('3 games imported and checked', 60)
  games = digests(path.join(vault, 'roms'))
  mediaBefore = files(path.join(vault, 'media'))

  await click('^Browse vault$')
  await click('^Import$', 300)
  await pick('^Local folder', second, 'What do you want from second?')
  await click('^Media and details for games I have')
  check('the rule is Fill gaps only', (await text()).includes('Fill gaps only'))
  await click('^Continue$')
  await see('Rule guide')
  await click('^Review import$')
  await see('2 games you already have')
  summary = {
    games: await stat('New games'),
    files: await stat('Media files'),
    details: await stat('Details'),
    away: await shown('isn’t in your vault$'),
  }
  check('nothing is replaced', (await text()).includes('Nothing you have is replaced.'))
  await click('^Start import$')
  await see('2 games of your vault updated', 60)
})

check(`the summary said no game, 1 picture, 1 detail, 1 game not in the vault: ${JSON.stringify(summary)}`,
  summary.games === 0 && summary.files === 1 && summary.details === 1 && summary.away === 1)
check('no game and no game file came', digests(path.join(vault, 'roms')) === games)
const added = files(path.join(vault, 'media')).filter(file => !mediaBefore.includes(file))
check(`the vault has the one new cover: ${added}`, added.length === summary.files &&
  sha256(path.join(vault, 'media', added[0])) === sha256(path.join(second, 'ES-DE/downloaded_media/gba/covers/Comet.png')))
const catalog = new DatabaseSync(path.join(vault, 'library.sqlite'), { readOnly: true })
const detail = field => catalog.prepare(`SELECT d.imported FROM release_fields d JOIN release_fields t
  ON t.release_id = d.release_id AND t.field = 'title' AND t.imported = 'Kite' WHERE d.field = ?`).get(field)?.imported
check('Kite has its description', detail('description') === DESCRIPTION)
check('the vault has three games', catalog.prepare(`SELECT count(*) AS n FROM games`).get().n === 3)
catalog.close()
check('both sources are unchanged', digests(first) === sources[0] && digests(second) === sources[1])
