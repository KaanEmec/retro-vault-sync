// Unplugged drives in the built app: the source drive of an import and the card of an export are
// unplugged while they copy, and the vault's drive between two starts. Each ends in its screen,
// goes on once the drive is back, and the vault opens again.
//
// A drive is a folder in /mnt (run.sh). Unplugging renames it away, which is what the system
// leaves behind once it has unmounted a drive: its folder is gone. Files the app holds open stay
// writable here, where a pulled drive fails them, so the app notices at its next file instead.
//
// node unplugged.mjs <app> <work folder>

import fs from 'node:fs'
import path from 'node:path'
import {
  bigLibrary, check, click, GAMES, importLibrary, isOff, reach, sleep, until, reviewExport, sameGames, see, text, vaultOpens,
  withApp,
} from './driver.mjs'

const [app] = process.argv.slice(2)
const library = '/mnt/STICK/library'
const vault = '/mnt/USB/vault'
const card = '/mnt/CARD/games'
const games = path.join(library, 'ROMs/gba')
bigLibrary(library)
fs.mkdirSync(vault, { recursive: true })
fs.mkdirSync(card, { recursive: true })

// As /media on a desktop, the folder of the drives is not the app's: an app that made a drive's
// folder again would write to the computer's own disk.
function move(from, to) {
  fs.chmodSync('/mnt', 0o755)
  fs.renameSync(from, to)
  fs.chmodSync('/mnt', 0o555)
}
const unplug = drive => move(`/mnt/${drive}`, `/mnt/.${drive}-unplugged`)
const plug = drive => move(`/mnt/.${drive}-unplugged`, `/mnt/${drive}`)

// Unplugged while it copies: the stopped screen, Continue without the drive, then with it.
async function pullDuringCopy(drive, place) {
  await reach(25)
  unplug(drive)
  await see('A location is not connected', 60)
  check(`the copy stopped and asks for ${drive}`,
    (await text()).includes(`${place} can’t be reached. Connect the card or drive, then continue.`))
  await click('^Continue$')
  // It checks the place again, refuses, and the screen stays.
  await sleep(2000)
  await until('Continue to answer', async () => !(await isOff('^Continue$')))
  await see('A location is not connected')
  check(`the app did not make ${drive}'s folder again`, !fs.existsSync(`/mnt/${drive}`))
  plug(drive)
  await click('^Continue$')
}

try {
  await withApp(app, async () => {
    await importLibrary(library, vault)
    await pullDuringCopy('STICK', library)
    await see(`${GAMES} games imported and checked`, 120)
    check('the vault has every game once', sameGames(games, path.join(vault, 'roms/gba')))

    await click('^View imported games')
    await reviewExport(card)
    await click(`^Export ${GAMES} games$`)
    await pullDuringCopy('CARD', card)
    await see(`${GAMES} games exported and checked`, 120)
    check('the card has every game with its bytes', sameGames(games, path.join(card, 'ROMs/gba')))
  })

  unplug('USB')
  await withApp(app, async () => {
    await see('Drive offline', 60)
    check('the first screen asks for the vault\'s drive', (await text()).includes('Reconnect USB and try again.'))
    await click('^Retry$')
    await see('The drive is still not connected.')
    plug('USB')
    await click('^Retry$')
    await vaultOpens('vault')
  })
  await withApp(app, () => vaultOpens('vault'))
} finally {
  // So that the work folder can be removed.
  fs.chmodSync('/mnt', 0o755)
}
