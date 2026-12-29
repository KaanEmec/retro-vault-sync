// Every word the app shows, in one place.
//
// Agreed words: Import copies into the vault, Export makes a library elsewhere. Location is where
// files land, Format is the software that reads them. Verified passed a check, Included belongs to
// this export only, Missing means that something expected isn't there, and Unknown is an answer.
// Never promise that a game will start.
//
// `common`, `status` and `media` are shared. Every screen has its own part below.

import { bytes, count, number } from './format'
import type {
  ApiError,
  CheckResult,
  Field,
  FileStatus,
  MediaType,
  Operation,
  QuestionKind,
  SortKey,
  SystemFileCondition,
} from './types'

const status: Record<FileStatus, string> & { discMissing: string } = {
  verified: 'Verified',
  missing: 'Missing',
  changed: 'Changed',
  unknown: 'Unknown',
  discMissing: 'Disc missing',
}

const media: Record<MediaType, string> = {
  cover: 'Cover',
  back_cover: 'Back cover',
  box_3d: '3D box',
  physical_media: 'Disc or cart art',
  screenshot: 'Screenshot',
  title_screen: 'Title screen',
  logo: 'Logo',
  marquee: 'Marquee',
  fanart: 'Fan art',
  mix: 'Mix image',
  bezel: 'Bezel',
  map: 'Map',
  video: 'Video',
  manual: 'Manual',
  other: 'Other picture',
}

const fields: Record<Field, string> = {
  title: 'Title',
  sort_title: 'Sort title',
  alt_titles: 'Other names',
  description: 'Description',
  developer: 'Developer',
  publisher: 'Publisher',
  genre: 'Genre',
  series: 'Series',
  players: 'Players',
  release_date: 'Released',
  rating: 'Rating',
  age_rating: 'Age rating',
  region: 'Region',
  language: 'Language',
  revision: 'Revision',
  favorite: 'Favourite',
  hidden: 'Hidden',
  completed: 'Completed',
  kid_game: 'For children',
  broken: 'Broken',
  play_count: 'Times played',
  play_time: 'Time played',
  last_played: 'Last played',
  emulator: 'Emulator',
  core: 'Core',
}

const conditions: Record<SystemFileCondition, string> = {
  verified: 'Verified',
  missing: 'Missing',
  changed: 'Changed',
  optional: 'Optional',
  unknown: 'Unknown',
  installation_needed: 'Installation needed',
}

const sort: Record<SortKey, string> = {
  title: 'Name',
  system: 'System',
  region: 'Region',
  bytes: 'Size',
  status: 'Status',
}

const errors: Partial<Record<ApiError['kind'], string>> = {
  io: 'A file could not be read or written',
  catalog: 'The catalog could not be read or written',
  drive_offline: 'The drive is not connected',
  destination_offline: 'The drive is not connected',
}

export const text = {
  common: {
    app: 'Retro Vault Sync',
    version: (version: string) => `Version ${version}`,
    back: 'Back',
    cancel: 'Cancel',
    close: 'Close',
    clear: 'Clear',
    undo: 'Undo',
    unknown: 'Unknown',
    missing: 'Missing',
    loading: 'Loading',
    games: (games: number) => count(games, 'game'),
    problems: (problems: number) => count(problems, 'problem'),
  },
  status,
  media,
  fields,
  conditions,
  errors: { ...errors, other: 'That did not work' },

  shell: {
    navigation: 'Navigation',
    main: 'Main',
    vault: 'Vault',
    import: 'Import',
    export: 'Export',
    exportSome: (games: number) => `Export · ${number(games)}`,
    copying: 'Copying',
    stopped: 'Stopped',
    backToVault: 'Back to vault',
    browse: 'Browse vault',
    appearance: 'Switch appearance',
    allGames: 'All games',
    favorites: 'Favourites',
    attention: 'Needs attention',
    review: (problems: number) => `Review · ${number(problems)}`,
    systemFiles: 'System files',
    systems: 'Systems',
    allSystems: 'All systems',
    tags: 'Tags',
    lastImport: 'Last import',
    activity: 'Activity',
    settings: 'Settings',
    size: (vault: string, size: number) => `${vault} · ${bytes(size)} of games`,
    verified: (games: number) => `${number(games)} verified`,
    keys: 'Up and down: inspect · Space: tick · /: search',
    notBuilt: 'This place is not built yet.',
  },

  progress: {
    importing: (place: string) => `Importing from ${place}`,
    exporting: (place: string) => `Exporting to ${place}`,
    stopped: (place: string) => `Copy stopped · ${place}`,
    stop: 'Stop',
    open: 'Open',
    copying: 'Copying',
    checking: 'Checking',
    lists: 'Writing lists',
    finished: 'Copy finished',
  },

  vault: {
    search: 'Find by title, genre, file or tag',
    filters: 'Filters',
    filtersOn: (filters: number) => `Filters · ${filters}`,
    games: 'Games',
    summary: (games: number, size: number) => `${count(games, 'game')} · ${bytes(size)}`,
    systemFilesFor: (system: string) => `System files for ${system}`,
    sort,
    genre: 'Genre',
    allStatuses: 'All statuses',
    allRegions: 'All regions',
    allTags: 'All tags',
    allMedia: 'All media',
    region: 'Region',
    status: 'Status',
    tag: 'Tag',
    media: 'Media',
    missingMedia: (kind: MediaType) => `Missing ${media[kind].toLowerCase()}`,
    edited: 'Edited by you',
    favorite: 'Favourite',
    select: (title: string) => `Select ${title}`,
    selectVisible: 'Select the games in view',
    selectAll: (games: number) => `Select all ${number(games)}`,
    selected: (games: number, hidden: number) =>
      `${number(games)} selected` + (hidden ? ` · ${number(hidden)} hidden` : ''),
    exportSelected: 'Export selected',
    range: (first: number, last: number, all: number) =>
      `${number(first)}–${number(last)} of ${number(all)}`,
    noMatch: 'No matching games',
    clearSearch: 'Clear search',
    clearFilters: 'Clear filters',
    empty: 'Your vault is empty',
    noGames: 'No games here',
    importGames: 'Import games',
  },

  details: {
    label: 'Game details',
  },
  start: {
    title: 'Bring your games together',
    text: 'A vault keeps your games, media and edits together. Export a copy in the format each launcher needs.',
    import: 'Import my games',
    importText: 'Start with an existing folder, file or SD card.',
    open: 'Open a vault',
    openText: 'Choose the folder of a vault you already have.',
  },
  systemFiles: {
    title: 'System files',
    intro: 'BIOS, firmware, support files and emulator settings.',
    console: 'Console',
    kind: 'File type',
    condition: 'Condition',
    allKinds: 'All types',
    allConditions: 'All conditions',
    groups: { bios: 'BIOS', firmware: 'Firmware', support: 'Support', settings: 'Settings' },
    entries: (entries: number) => count(entries, 'entry', 'entries'),
    noMatch: 'No matching files',
    tryOther: 'Try a different system or type.',
    reset: 'Reset',
    none: 'No system files yet',
    noneText: 'Import brings the BIOS files and settings it finds.',
    requirement: 'Requirement',
    role: 'Role',
    system: 'System',
    emulator: 'Emulator',
    region: 'Region',
    version: 'Version',
    needed: 'Needed',
    required: { true: 'Required', false: 'Optional' } as Record<string, string>,
    inVault: 'In the vault',
    file: 'File',
    size: 'Size',
    noFile: 'No file in the vault.',
    verifiedCopy: 'Verified copy',
    verifiedText: 'Checked against the vault record.',
    notes: {
      missing: 'Missing from the vault',
      changed: 'The file has changed',
      optional: 'Optional file',
      unknown: 'Not known whether it is needed',
      installation_needed: 'Install it on the device',
    } satisfies Record<Exclude<SystemFileCondition, 'verified'>, string>,
    locate: 'Locate file',
    leftOut: 'Left out',
    linked: (games: number) => count(games, 'linked game'),
    more: (games: number) => `and ${number(games)} more`,
  },
  locate: {
    title: (name: string) => `Locate ${name}`,
    intro: 'Choose your own file. Its content is compared before anything is copied.',
    folder: 'Look through a folder',
    folderIntro: 'Choose a folder to search for everything that is missing. Nothing changes yet.',
    chooseFile: 'Choose file',
    lookThrough: 'Look through a folder',
    verdict: { exact: 'Contents match', likely: 'Likely match', different: 'Different file' },
    completes: (games: number) =>
      `One copy serves ${count(games, 'game')}. The source stays intact.`,
    nothing: 'Nothing missing was found in this folder.',
    import: (files: number) => (files > 1 ? `Import ${number(files)} files` : 'Import file'),
  },
  check: {
    start: 'Check files',
    stop: 'Stop',
    checking: 'Checking files',
    complete: 'Check complete',
    incomplete: 'Not every file was checked',
    last: (time: string) => `Last check · ${time}`,
    result: (result: CheckResult) =>
      [
        `${count(result.files, 'file')} in the vault`,
        `${number(result.missing)} missing`,
        `${number(result.changed)} changed`,
        ...(result.unchecked
          ? [`${number(result.unchecked)} could not be checked. Is every drive connected?`]
          : []),
      ].join(' · '),
  },
  attention: {
    title: 'Needs attention',
    intro: 'Review file problems separately from possible matches.',
    showIgnored: (items: number) => `Show ignored · ${number(items)}`,
    undo: 'Undo last action',
    backToGame: 'Back to the game',
    showAll: 'Show everything',
    problemsTitle: 'Problems',
    problems: (problems: number) => `Problems · ${number(problems)}`,
    questionsTitle: 'Questions',
    noProblems: 'No unresolved file problems.',
    noQuestions: 'No pending matches.',
    inOrder: 'Everything is in order',
    inOrderText: 'No file problems and no open questions.',
    onlyIgnored: (items: number) => `Nothing left but ${count(items, 'ignored item')}`,
    affected: (games: number, names: string, more: number) =>
      `${count(games, 'game')}: ${names}` + (more > 0 ? ` and ${number(more)} more` : ''),
    ignore: 'Ignore',
    restore: 'Restore',
    locate: 'Locate',
    compare: 'Compare',
    review: 'Review',
    expected: 'Expected',
    current: 'Current',
    file: 'File',
    size: 'Size',
    fingerprint: 'SHA-256',
    changedAt: 'Changed',
    locateOriginal: 'Locate the original',
    useCurrent: 'Use the current file',
    vaultNow: 'In the vault',
    incoming: 'Incoming',
    groups: {
      'file-name-match': {
        title: 'Suggested matches',
        accept: 'Accept match',
        reject: 'Not this game',
        acceptAll: (items: number) => `Accept ${number(items)} suggested matches`,
        rejectAll: 'None of these',
      },
      field: {
        title: 'Incoming changes',
        accept: 'Use incoming',
        reject: 'Keep mine',
        acceptAll: (items: number) => `Use all ${number(items)} incoming`,
        rejectAll: 'Keep all of mine',
      },
      media: {
        title: 'Incoming artwork',
        accept: 'Use new picture',
        reject: 'Keep mine',
        acceptAll: (items: number) => `Use all ${number(items)} new pictures`,
        rejectAll: 'Keep all of mine',
      },
      'unmatched-media': {
        title: 'Artwork without a certain game',
        accept: 'Link to this game',
        reject: 'Not this game',
        acceptAll: (items: number) => `Link all ${number(items)}`,
        rejectAll: 'None of these',
      },
      system: {
        title: 'Systems to confirm',
        accept: 'Use this system',
        reject: 'Not this system',
        acceptAll: (items: number) => `Accept ${number(items)} suggested systems`,
        rejectAll: 'None of these',
      },
    } satisfies Record<QuestionKind, object>,
  },
  import: {
    title: 'Import',
  },
  export: {
    title: 'Export',
  },
  activity: {
    title: 'Activity',
    intro: 'Resume a copy or review an earlier report.',
    inProgress: 'In progress',
    reports: 'Reports',
    empty: 'No imports or exports yet.',
    summary: ({ kind, state, games, doneBytes, totalBytes }: Operation) => {
      const [name, doing, done] =
        kind === 'export'
          ? ['Export', 'Exporting', 'exported']
          : ['Import', 'Importing', 'imported']
      const copied = `${totalBytes ? Math.floor((doneBytes / totalBytes) * 100) : 0}% copied`
      return {
        running: `${doing} ${count(games, 'game')} · ${copied}`,
        interrupted: `${name} stopped · ${copied} · Continue or discard`,
        partial: `${name} partly finished · ${count(games, 'game')}`,
        done: `${count(games, 'game')} ${done} and checked`,
        discarded: `${name} discarded · ${count(games, 'game')}`,
      }[state]
    },
  },
  settings: {
    title: 'Settings',
  },
}

/** The title and explanation of a rejected command. */
export function errorText(error: unknown): { title: string; text: string } {
  const { kind, message } = error as Partial<ApiError>
  return {
    title: (kind && text.errors[kind]) || text.errors.other,
    text: message ?? String(error),
  }
}
