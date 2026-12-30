// The main path in the built app on Linux: first opening, import layout A with Everything, edit a title, choose
// the second cover, export to ES-DE. Runs inside the container of `run.sh`, which starts Xvfb and
// tauri-driver.
//
// node main-path.mjs <app> <work folder with source/, vault/ and card/>

import fs from 'node:fs'
import path from 'node:path'
import { check, choose, click, digests, FIND, js, pick, see, sha256, text, type, until, withApp } from './driver.mjs'

const [app, work] = process.argv.slice(2)
const source = path.join(work, 'source')
const vault = path.join(work, 'vault')
const card = path.join(work, 'card')
const TITLE = 'Voyage & Tide: Linux Cut'
// What J7.6 expects of this game on ES-DE (crates/engine/tests/journeys/devices.rs).
const GAMELIST = `<?xml version="1.0"?>
<gameList>
\t<game>
\t\t<path>./Sea/Voyage.m3u</path>
\t\t<name>${TITLE.replace('&', '&amp;')}</name>
\t\t<sortname>Voyage</sortname>
\t\t<releasedate>19981003T000000</releasedate>
\t\t<rating>0.8</rating>
\t\t<favorite>true</favorite>
\t</game>
</gameList>
`
const COVER = 'a1b7eb81d77385f384307de578f84aff4277c11d599c1462ecf1b19daaf75c52'

const before = digests(source)
await withApp(app, async () => {
  // Everything takes two steps: the source, then the vault folder and Start import.
  await see('Bring your games together')
  await click('^Import my games')
  await pick('^Add a separate media folder', path.join(source, 'Alternates'))
  await pick('^Local folder', source, 'What do you want from source?')
  check('Everything is the chosen route', await js(`${FIND}; return Boolean(hit?.checked)`, '^Everything', 'input'))
  await pick('^Choose vault folder', vault)
  await click('^Start import$')
  await see('1 game imported and checked')

  await click('^View imported games')
  await click('^Edit details')
  await type('^Title$', TITLE)
  await click('^Save changes')
  await see(TITLE)
  await click('^Manage$')
  await click('^Voyage \\(2\\)\\.png')
  await until('the second cover as main', async () =>
    js(`${FIND}; return Boolean(hit)`, '^Voyage \\(2\\)\\.png .*Main$', 'button'))
  await click('^Close$')
  await until('the dialog to close', async () => !(await text()).includes('Manage media'))

  // Export waits until the import's own work after the copy is finished.
  await click('^Export$', 300)
  await pick('^Local folder', card)
  await choose('^Format$', 'ES-DE')
  await choose('^Target platform$', 'Linux')
  await click('^Review export$')
  await see('Review before exporting')
  // Invented games come without the console's system files.
  await click('^Continue without this file')
  await click('^Export 1 game$')
  await see('1 game exported and checked')
})

const games = path.join(card, 'ROMs/psx/Sea/Voyage.m3u')
const read = file => fs.readFileSync(path.join(card, file), 'utf8')
check('the game list has the edited title', read('ES-DE/gamelists/psx/gamelist.xml') === GAMELIST)
check('the playlist names both discs', read('ROMs/psx/Sea/Voyage.m3u/Voyage.m3u') === 'D1/Day.cue\nD2/Night.cue\n')
check('the second cover was exported', sha256(path.join(card, 'ES-DE/downloaded_media/psx/covers/Sea/Voyage.m3u.png')) === COVER)
for (const disc of ['D1/Day.cue', 'D1/Day data.bin', 'D1/Day audio.bin', 'D2/Night.cue', 'D2/Night.bin']) {
  check(`${disc} has the bytes of the source`, sha256(path.join(games, disc)) === sha256(path.join(source, 'ROMs/psx/Sea', disc)))
}
check('the source is unchanged', digests(source) === before)
