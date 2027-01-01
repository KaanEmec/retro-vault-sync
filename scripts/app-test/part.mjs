// Only a part with one system: of a source with Game Boy Advance and Super Nintendo games, only
// the Game Boy Advance games and their cover come into a new vault, as the summary says.
//
// node part.mjs <app> <empty work folder with vault/>

import path from 'node:path'
import { check, click, digests, files, pick, png, see, sha256, shown, stat, tick, withApp, writeLibrary } from './driver.mjs'

const [app, work] = process.argv.slice(2)
const source = path.join(work, 'source')
const vault = path.join(work, 'vault')
const list = (...names) => `<?xml version="1.0"?>\n<gameList>${names.map(([file, name]) =>
  `<game><path>./${file}</path><name>${name}</name></game>`).join('')}</gameList>\n`
writeLibrary(source, {
  'ROMs/gba/Comet.gba': null,
  'ROMs/gba/Kite.gba': null,
  'ROMs/snes/Racer.sfc': null,
  'ROMs/snes/Hopper.sfc': null,
  'ES-DE/gamelists/gba/gamelist.xml': list(['Comet.gba', 'Comet'], ['Kite.gba', 'Kite']),
  'ES-DE/gamelists/snes/gamelist.xml': list(['Racer.sfc', 'Racer'], ['Hopper.sfc', 'Hopper']),
  'ES-DE/downloaded_media/gba/covers/Comet.png': png(60, 80, [200, 40, 40]),
  'ES-DE/downloaded_media/snes/covers/Racer.png': png(60, 80, [40, 200, 40]),
})
const before = digests(source)
let summary
await withApp(app, async () => {
  await see('Bring your games together')
  await click('^Import my games')
  await pick('^Local folder', source, 'What do you want from source?')
  await click('^Only a part')
  await pick('^Choose vault folder', vault)
  await click('^Continue$')
  await see('Choose games')
  await tick('^Select Game Boy Advance$')
  await see('2 games selected')
  await click('^Continue$')
  await see('Nothing is copied yet.')
  summary = { games: await stat('New games'), systems: await shown('^\\d+ systems?$'), files: await stat('Media files') }
  await click('^Start import$')
  await see('2 games imported and checked', 60)
})

check('the summary named 2 games, 1 system and 1 picture', summary.games === 2 && summary.systems === 1 && summary.files === 1)
const roms = files(path.join(vault, 'roms'))
check(`the vault has only the two chosen games: ${roms}`, roms.join() === ['gba/Comet.gba', 'gba/Kite.gba'].join())
for (const game of roms) {
  check(`${game} has the bytes of the source`, sha256(path.join(vault, 'roms', game)) === sha256(path.join(source, 'ROMs', game)))
}
const media = files(path.join(vault, 'media'))
check(`the vault has the one cover of the summary: ${media}`, media.length === summary.files && media[0].startsWith('gba/'))
check('the source is unchanged', digests(source) === before)
