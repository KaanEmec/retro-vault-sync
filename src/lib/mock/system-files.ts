import type { Api } from '../api'
import type * as T from '../types'
import type { MockGame } from './games'
import { fail, reference, type World } from './world'

interface Entry {
  name: string
  group: T.SystemFileGroup
  system: string
  usedBy: string
  condition: T.SystemFileCondition
  bytes: number
  role: string
  required: boolean | null
  consequence: string
  needs: (game: MockGame) => boolean
}

const entry = (
  name: string,
  group: T.SystemFileGroup,
  system: string,
  usedBy: string,
  role: string,
  bytes: number,
  more: Partial<Entry> = {},
): Entry => ({
  name,
  group,
  system,
  usedBy,
  role,
  bytes,
  condition: 'verified',
  required: group === 'bios',
  consequence: group === 'bios' ? 'Games of this region may not start.' : 'Nothing else changes.',
  needs: (game) => game.system === system,
  ...more,
})
const boot = (region: string): Partial<Entry> => ({
  needs: (game) => game.system === 'psx' && game.region === region,
})

const entries: Entry[] = [
  entry('scph5502.bin', 'bios', 'psx', 'Beetle PSX · Europe', 'EU boot image', 524288, {
    ...boot('Europe'),
    condition: 'missing',
  }),
  entry('scph5501.bin', 'bios', 'psx', 'Beetle PSX · USA', 'US boot image', 524288, boot('USA')),
  entry(
    'scph5500.bin',
    'bios',
    'psx',
    'Beetle PSX · Japan',
    'JP boot image',
    524288,
    boot('Japan'),
  ),
  entry('gba_bios.bin', 'firmware', 'gba', 'mGBA · Boot animation', 'Boot ROM', 16384, {
    condition: 'optional',
    required: false,
    consequence: 'Games start without the boot animation.',
  }),
  entry('gb_bios.bin', 'firmware', 'gb', 'mGBA · Boot animation', 'Boot ROM', 256, {
    required: false,
  }),
  entry('Blue Meridian.m3u', 'support', 'psx', 'Disc playlist · 2 entries', 'Disc order', 98, {
    needs: (game) => game.id === 2,
  }),
  entry('Blade Rush.ips', 'support', 'snes', 'Patch · 1 game', 'Translation patch', 104858, {
    needs: (game) => game.id === 22,
  }),
  entry('Mega Drive.rmp', 'settings', 'megadrive', 'RetroArch · Remap', 'Controller', 912),
  entry('snes9x.opt', 'settings', 'snes', 'RetroArch · Core options', 'Preset', 1204, {
    condition: 'unknown',
    required: null,
  }),
]

const condition = (world: World, file: Entry) =>
  world.located.has(file.name) ? 'verified' : file.condition

export function systemFileRows(world: World): T.SystemFileRow[] {
  return entries.map((file) => ({
    id: file.name,
    group: file.group,
    name: file.name,
    system: file.system,
    usedBy: file.usedBy,
    condition: condition(world, file),
    games: world.games.filter(file.needs).length,
  }))
}

export function gamesNeeding(world: World, id: string): MockGame[] {
  const file = entries.find((file) => file.name === id)
  return file ? world.games.filter(file.needs) : []
}

type SystemFilesApi = Pick<
  Api,
  'systemFiles' | 'systemFileDetails' | 'checkFile' | 'findMissingFiles' | 'acceptFiles'
>

export function systemFilesApi(world: World): SystemFilesApi {
  const match = (target: T.LocateTarget, path: string): T.LocateMatch => {
    const expected = target.kind === 'system_file' ? target.id : target.name
    // The preview can't read files, so the name decides.
    const same = path.split('/').at(-1) === expected
    return {
      target,
      expected,
      path,
      bytes: 524288,
      match: same ? 'exact' : 'different',
      reason: same ? 'The contents match.' : 'The contents do not match this requirement.',
      games: target.kind === 'system_file' ? gamesNeeding(world, target.id).length : 1,
    }
  }

  return {
    systemFiles: async () => systemFileRows(world),
    async systemFileDetails(id) {
      const file = entries.find((file) => file.name === id) ?? fail('invalid', `No file ${id}`)
      const present = !['missing', 'optional'].includes(condition(world, file))
      return {
        ...systemFileRows(world).find((row) => row.id === id)!,
        path: present ? `system/${file.system}/${file.name}` : null,
        bytes: present ? file.bytes : null,
        uses: [
          {
            system: file.system,
            role: file.role,
            emulator: file.usedBy.split(' · ')[0]!,
            region: file.group === 'bios' ? file.usedBy.split(' · ')[1]! : null,
            version: null,
            required: file.required,
            consequence: file.consequence,
          },
        ],
        examples: gamesNeeding(world, id).slice(0, 12).map(reference),
        leftOut: id === 'snes9x.opt' ? 'retroarch.cfg holds a login and was left out.' : null,
      }
    },
    checkFile: async (target, path) => match(target, path),
    async findMissingFiles(folder) {
      await world.work('scan', (step) => step({ done: 0, total: 0, current: 'BIOS' }))
      const targets: T.LocateTarget[] = [
        ...systemFileRows(world)
          .filter((file) => file.condition === 'missing')
          .map((file) => ({ kind: 'system_file' as const, id: file.id })),
        ...world.games
          .filter((game) => game.missingDisc)
          .map((game) => ({
            kind: 'game_file' as const,
            gameId: game.id,
            name: `${game.base} (Disc 2).${game.extension}`,
          })),
      ]
      return targets.map((target) =>
        match(target, `${folder}/${target.kind === 'system_file' ? target.id : target.name}`),
      )
    },
    async acceptFiles(matches) {
      if (matches.some((match) => match.match === 'different')) {
        fail('refused', 'This file has other content than expected.')
      }
      for (const { target } of matches) {
        if (target.kind === 'system_file') world.located.add(target.id)
        else {
          world.games = world.games.map((game) =>
            game.id === target.gameId ? { ...game, status: 'verified', missingDisc: null } : game,
          )
        }
      }
      world.changed()
    },
  }
}
