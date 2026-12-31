// Prints what the app has to credit, in the shape of `Credit` in src/lib/types.ts: the app, the
// sources of the reference data and the packages that are built into it.
//
// node scripts/credits.mjs > credits.json

import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const read = (path) => readFileSync(join(root, path), 'utf8')
const credit = (kind, name, licence, url) => ({ name, licence, url, kind })

function dataSources() {
  // The table of data/SOURCES.md: | name | repository | commit | licence |
  const table = [
    ...read('data/SOURCES.md').matchAll(/^\| (\S+) \| (https:\S+) \| \w{40} \| (.+) \|$/gm),
  ]
  // Game database: source, licence, notice.
  const lists = read('data/gamedb/sources.tsv').trim().split('\n').slice(1)
  if (!table.length || !lists.length) throw new Error('No data sources found')
  // Two tables can use the same source.
  const sources = new Map(table.map(([, name, url, licence]) => [url, { name, url, licence }]))
  return [
    ...[...sources.values()].map(({ name, url, licence }) => credit('data', name, licence, url)),
    // Named in the text of data/SOURCES.md, not in its table.
    credit('data', 'libretro core info', 'MIT', 'https://github.com/libretro/libretro-core-info'),
    credit(
      'data',
      'Recalbox BIOS list, facts only',
      'own licence, no commercial use',
      'https://gitlab.com/recalbox/recalbox',
    ),
    credit(
      'data',
      'LaunchBox alternate platform names, facts only',
      'none stated, used on legal advice',
      'https://gamesdb.launchbox-app.com/',
    ),
    ...lists.map((line) => {
      const [name, licence] = line.split('\t')
      return credit('data', `Game database: ${name}`, licence, '')
    }),
  ]
}

function rustPackages() {
  const args = ['metadata', '--format-version', '1', '--locked']
  const metadata = JSON.parse(execFileSync('cargo', args, { cwd: root, maxBuffer: 1 << 28 }))
  const nodes = new Map(metadata.resolve.nodes.map((node) => [node.id, node]))
  const packages = new Map(metadata.packages.map((one) => [one.id, one]))
  const app = metadata.packages.find((one) => one.name === 'retro-vault-sync')
  // Only what is linked into the app: no tools of the build and no tests.
  const linked = new Set([app.id])
  for (const id of linked) {
    for (const dep of nodes.get(id).deps) {
      if (dep.dep_kinds.some((use) => use.kind === null)) linked.add(dep.pkg)
    }
  }
  return [...linked]
    .map((id) => packages.get(id))
    .filter((one) => one.source)
    .map((one) =>
      credit(
        'library',
        `${one.name} ${one.version}`,
        one.license ?? 'see the package',
        one.repository ?? '',
      ),
    )
}

function npmPackages() {
  const { packages } = JSON.parse(read('package-lock.json'))
  // Svelte is a development dependency, but its runtime is part of the window.
  const names = new Set(['svelte', ...Object.keys(packages[''].dependencies)])
  for (const name of names) {
    Object.keys(packages[`node_modules/${name}`].dependencies ?? {}).forEach((dep) =>
      names.add(dep),
    )
  }
  return [...names].map((name) => {
    const { version, license } = packages[`node_modules/${name}`]
    return credit('library', `${name} ${version}`, license, `https://www.npmjs.com/package/${name}`)
  })
}

const libraries = [...rustPackages(), ...npmPackages()].sort((a, b) => a.name.localeCompare(b.name))
const app = credit('app', 'Retro Vault Sync', 'GPL-3.0-only', '')
console.log(JSON.stringify([app, ...dataSources(), ...libraries], null, 1))
