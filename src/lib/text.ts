// Every word the app shows, in one place.
//
// Agreed words: Import copies into the vault, Export makes a library elsewhere. Location is where
// files land, Format is the software that reads them. Verified passed a check, Included belongs to
// this export only, Missing means that something expected isn't there, and Unknown is an answer.
// Never promise that a game will start.
//
// `common`, `status` and `media` are shared. Every screen has its own part below.

import { bytes, count, number } from './format'
import type { ApiError, Field, FileStatus, MediaType, SortKey, SystemFileCondition } from './types'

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
  vault_missing: 'There is no vault in this folder',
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
    otherVault: 'Open another vault',

    layout: 'View',
    layouts: { inspector: 'Inspector', panel: 'Bottom panel', grid: 'Wide grid' },
    media: 'Media',
    present: 'Present',
    missing: 'Missing',
    discArt: 'Disc art',
    cartArt: 'Cart art',
    mark: (kind: string, present: boolean, title: string) =>
      `${kind} ${present ? 'present' : 'missing'} · ${title}`,

    tagSome: 'Tag',
    more: 'More',
    someSelected: (games: number) => `${count(games, 'game')} selected`,
    addFavorites: 'Mark as favourites',
    addFavoritesText: 'Include in the Favourites filter',
    dropFavorites: 'Remove from favourites',
    dropFavoritesText: 'The games stay in the vault',
    changeSystem: 'Change system',
    changeSystemText: 'Move the files. Keep edits, media and links',
    remove: 'Remove from vault',
    removeText: 'Review before removing',
    changed: {
      favorite: (games: number) => `Favourites changed for ${count(games, 'game')}`,
      tags: (games: number) => `Tags changed for ${count(games, 'game')}`,
      system: (games: number) => `System changed for ${count(games, 'game')}`,
    },
  },

  tags: {
    title: 'Edit tags',
    assigned: 'Assigned',
    some: (games: number, all: number) => `${number(games)} of ${number(all)}`,
    add: 'Add to all',
    remove: 'Remove from all',
    new: 'New tag',
    newHint: 'New tag name',
    note: 'Tags help you filter the vault. They never start an export.',
    apply: 'Apply tags',
  },
  changeSystem: {
    title: (games: number) => `Change system of ${count(games, 'game')}`,
    text: 'The files move to the folder of the new system. Titles, edits, tags and media stay as they are.',
    system: 'New system',
    choose: 'Choose a system',
    apply: 'Change system',
  },
  remove: {
    title: (games: number) => `Remove ${count(games, 'game')}?`,
    text: 'Only files used exclusively by these games go to the computer’s bin. Shared assets, import sources and earlier exports stay intact.',
    files: 'Files to the bin',
    amount: (files: number, size: number) => `${number(files)} · ${bytes(size)}`,
    shared: 'Shared files that stay',
    hidden: (games: number) =>
      `${number(games)} of them ${games === 1 ? 'is' : 'are'} hidden by the search or filters.`,
    apply: 'Remove from vault',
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
    create: 'Create an empty vault',
    createIn: 'Choose an empty folder for the new vault',
    recent: 'Recent vaults',
    openOther: 'Open another vault',
    retry: 'Retry',
    lastSeen: 'Last location',

    offline: 'Drive offline',
    offlineText: (drive: string) =>
      `Reconnect ${drive || 'the drive'} and try again. Your games stay as they are, and nothing counts as missing.`,
    offlineStill: 'The drive is still not connected.',
    moved: 'Folder moved',
    movedText: (vault: string) =>
      `${vault} is no longer in its last location. Locate the whole vault to open it again.`,
    locate: 'Locate the whole vault',
    locateText: 'The app checks that it is the same vault.',
    damaged: 'Catalog damaged',
    damagedText: (vault: string) =>
      `The catalog of ${vault} can’t be read. It holds your titles, edits and links. Choose a backup to restore.`,
    backups: 'Backups',
    noBackup: 'No usable backup',
    noBackupText: (vault: string) =>
      `The catalog library.sqlite of ${vault} can’t be read, and no backup of it was found. It held your titles, edits and links. Adding the games again does not bring them back.`,
    fullBackup: 'Locate a full backup',
    fullBackupText: 'Choose a copy of the whole vault folder.',
    backup: (games: number, later: number | null) =>
      `${count(games, 'game')} · ` +
      (later === null
        ? 'later changes unknown'
        : later
          ? `${count(later, 'later change')} not included`
          : 'nothing changed since'),
    newer: 'Newer vault version',
    newerText: (vault: string, schema: number) =>
      `Update Retro Vault Sync before opening ${vault}. Its catalog has version ${schema}, which this app can’t read. Nothing in the vault was changed.`,
    inUse: 'Vault in use',
    inUseText: (vault: string) =>
      `${vault} is open in another window or on another computer. Close it there and try again.`,
    inUseStill: 'The vault is still open elsewhere.',

    restore: 'Restore this backup?',
    restoreText: (date: string) =>
      `${date}. This replaces the catalog, edits and links with the snapshot.`,
    restoreLoss: (later: number | null) =>
      later === null
        ? 'Later edits may be lost.'
        : later
          ? `${count(later, 'later edit or answer', 'later edits and answers')} will be lost.`
          : 'No later edits will be lost.',
    restoreFiles: 'This cannot bring back missing game or media files.',
    restoreNow: 'Restore snapshot',
  },
  systemFiles: {
    title: 'System files',
  },
  attention: {
    title: 'Needs attention',
  },
  import: {
    title: 'Import',
  },
  export: {
    title: 'Export',
  },
  activity: {
    title: 'Activity',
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
