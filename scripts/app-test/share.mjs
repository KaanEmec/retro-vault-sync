// A disconnected share in the built app: an export to a share that the system lists but that
// isn't mounted is refused with how to connect it, writes nothing, and the vault opens again.
//
// A share listed in /etc/fstab that isn't mounted leaves an empty folder at its mount point, and
// that is what the app looks for on Linux. A share that drops while it is mounted can't be made
// here: CIFS and NFS can't be mounted in a rootless container, and there is no FUSE filesystem to
// stand in for one.
//
// node share.mjs <app> <work folder>

import fs from 'node:fs'
import path from 'node:path'
import { bigLibrary, check, click, importLibrary, isOff, pick, see, sleep, text, vaultOpens, withApp } from './driver.mjs'

const [app, work] = process.argv.slice(2)
const library = path.join(work, 'library')
const vault = path.join(work, 'vault')
const share = '/mnt/NAS'
bigLibrary(library)
fs.mkdirSync(share)
fs.writeFileSync('/etc/fstab', `//nas.local/games ${share} cifs credentials=/etc/nas-login,uid=1000 0 0\n`)

async function seeOffline() {
  await see('Location unavailable')
  check('the export says how to connect the share',
    (await text()).includes('Open the share in your file manager. Then try again. Sign in there. This app never asks for the password.'))
  check('Review export is off', await isOff('^Review export$'))
}

await withApp(app, async () => {
  await importLibrary(library, vault)
  await click('^View imported games', 120)
  await click('^Export$')
  await pick('^Network location', share)
  await seeOffline()
  await click('^Retry$')
  await sleep(2000)
  await seeOffline()
})
check('nothing was written to the share\'s folder', fs.readdirSync(share).length === 0)

await withApp(app, () => vaultOpens('vault'))
