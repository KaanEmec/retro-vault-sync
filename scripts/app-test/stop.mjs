// Stop in the built app: an import stopped with Stop goes on with Continue, and an export stopped
// with Stop is still there after a restart and is discarded. The vault opens after each.
//
// node stop.mjs <app> <work folder>

import fs from 'node:fs'
import path from 'node:path'
import {
  bigLibrary, check, click, digests, GAMES, importLibrary, leftovers, reach, reviewExport, sameGames, see, sha256, text,
  vaultOpens, withApp,
} from './driver.mjs'

const [app, work] = process.argv.slice(2)
const library = path.join(work, 'library')
const vault = path.join(work, 'vault')
const card = path.join(work, 'card')
bigLibrary(library)
const before = digests(library)

// What the screens document asks of a stopped copy: why, the last checked file, what remains,
// Continue and Discard unfinished work.
async function seeStopped() {
  await see('You stopped this copy')
  const shown = await text()
  for (const wanted of ['Copy stopped', 'Continue whenever you like.', 'Last checked file', 'Still to copy',
    'Continue from the last checked file', 'Discard unfinished work', 'Continue']) {
    check(`the stopped copy shows "${wanted}"`, shown.includes(wanted))
  }
}

await withApp(app, async () => {
  await importLibrary(library, vault)
  await reach(25)
  await click('^Stop$')
  await seeStopped()
  await click('^Continue$')
  await see(`${GAMES} games imported and checked`, 120)
  check('the continued import has every game once', sameGames(path.join(library, 'ROMs/gba'), path.join(vault, 'roms/gba')))

  await click('^View imported games')
  await reviewExport(card)
  await click(`^Export ${GAMES} games$`)
  await reach(25)
  await click('^Stop$')
  await seeStopped()
})

await withApp(app, async () => {
  await vaultOpens('vault')
  await click('^Activity$')
  await see('Export stopped')
  check('Activity lists the stopped export', (await text()).includes('stopped by you · Continue or discard'))
  await click('^Stopped$')
  await see('You stopped this copy')
  await click('^Discard unfinished work$')
  await see('Discard unfinished work?')
  // Stop already removed the copy of the file it was writing.
  check('the question counts the temporary copies there are',
    (await text()).includes(`${leftovers(card).length} temporary copies`))
  await click('^Discard$')
  await see('Unfinished work discarded')
})
check('no temporary copies are left at the destination', leftovers(card).length === 0)
const kept = fs.readdirSync(path.join(card, 'ROMs/gba')).filter(name => !name.startsWith('.'))
check(`the ${kept.length} games exported before Stop are kept with their bytes`, kept.length > 0 &&
  kept.every(name => sha256(path.join(card, 'ROMs/gba', name)) === sha256(path.join(library, 'ROMs/gba', name))))

await withApp(app, async () => {
  await vaultOpens('vault')
  check('the vault no longer shows a stopped copy', !(await text()).includes('Stopped'))
})
check('the library is unchanged', digests(library) === before)
