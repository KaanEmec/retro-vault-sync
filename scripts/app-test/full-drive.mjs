// A full drive in the built app: an export that doesn't fit is refused before anything is
// written, and a drive that fills up while the export copies ends in "The drive is full". Files
// outside the destination stay as they were, the export goes on once there is room, and the
// vault opens again. /mnt/SMALL is the 700 MB drive of run.sh.
//
// node full-drive.mjs <app> <work folder>

import fs from 'node:fs'
import path from 'node:path'
import {
  bigLibrary, check, click, digests, GAMES, importLibrary, isOff, leftovers, reviewExport, sameGames, see, text,
  vaultOpens, withApp,
} from './driver.mjs'

const [app, work] = process.argv.slice(2)
const library = path.join(work, 'library')
const vault = path.join(work, 'vault')
const drive = '/mnt/SMALL'
const card = path.join(drive, 'games')
const filler = path.join(drive, 'filler')
bigLibrary(library)
fs.mkdirSync(card)
fs.writeFileSync(path.join(drive, 'notes.txt'), 'Not for the app.\n')
const used = () => { const s = fs.statfsSync(drive); return (s.blocks - s.bfree) * s.bsize }

// Something else takes all the room that is left, as another program writing to the drive would.
function fill() {
  const fd = fs.openSync(filler, 'a')
  try {
    for (const mb = Buffer.alloc(1 << 20); ;) fs.writeSync(fd, mb)
  } catch (error) {
    if (error.code !== 'ENOSPC') throw error
  } finally {
    fs.closeSync(fd)
  }
}

let outside
await withApp(app, async () => {
  await importLibrary(library, vault)
  await see(`${GAMES} games imported and checked`, 120)
  await click('^View imported games')
  outside = [digests(library), digests(path.join(vault, 'roms')), fs.readFileSync(path.join(drive, 'notes.txt'), 'utf8')]

  // 640 MB of games and 500 MB free.
  fs.writeFileSync(filler, Buffer.alloc(200 << 20))
  await reviewExport(card)
  await see('more space')
  check('the review says the export does not fit', (await text()).includes('Does not fit'))
  check(`Export ${GAMES} games is off`, await isOff(`^Export ${GAMES} games$`))
  check('nothing was written to the destination', fs.readdirSync(card).length === 0)

  // A space blocker has no Check again: back to the destination, which looks at the drive again.
  fs.rmSync(filler)
  await click('^Change destination$')
  await click('^Look again$')
  await click('^Review export$')
  await see('Ready to export')
  await click(`^Export ${GAMES} games$`)
  // Fill the drive once the export has written some of the games. A tight loop, because a copy
  // to memory is fast.
  const start = used()
  for (const end = Date.now() + 60_000; used() - start < 100e6;) if (Date.now() > end) throw new Error('nothing written')
  fill()
  await see('The drive is full', 60)
  const shown = await text()
  check('the copy stopped and says what to do', shown.includes('Copy stopped') &&
    shown.includes('Free some space on the drive that this copy writes to, then continue.'))
})
check('the library, the vault and the note outside the destination are unchanged',
  [digests(library), digests(path.join(vault, 'roms')), fs.readFileSync(path.join(drive, 'notes.txt'), 'utf8')].join() === outside.join())
check('the export wrote nothing outside the destination',
  fs.readdirSync(drive).sort().join() === ['filler', 'games', 'notes.txt'].join())

await withApp(app, async () => {
  await vaultOpens('vault')
  fs.rmSync(filler)
  await click('^Stopped$')
  await see('The drive is full')
  await click('^Continue$')
  await see(`${GAMES} games exported and checked`, 120)
})
check('the continued export has every game with its bytes', sameGames(path.join(library, 'ROMs/gba'), path.join(card, 'ROMs/gba')))
check('no temporary copies are left', leftovers(card).length === 0)

await withApp(app, () => vaultOpens('vault'))
