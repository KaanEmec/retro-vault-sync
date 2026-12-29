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
    openOther: 'Open another vault',
    vault: 'Vault',
    size: 'Vault size',
    free: 'Free space',
    lastBackup: 'Last catalog backup',
    noBackup: 'None yet',
    showFolder: 'Show folder',
    showFolderText: 'Open the vault in the file manager',
    restore: 'Restore catalog',
    restoreText: 'Review the latest snapshot',
    move: 'Move or back up the vault',
    moveText: 'Keep the entire folder together',
    moveTitle: 'Keep the folder together',
    moveSteps: (path: string) =>
      `Close the app. Copy ${path} including library.sqlite, media and original files. Open the copied folder and verify it before retiring the old drive.`,
    appearance: 'Appearance',
    theme: 'Theme',
    themes: { system: 'Default', light: 'Light', dark: 'Dark' },
    maintenance: 'Maintenance',
    rebuild: 'Rebuild search and thumbnails',
    rebuildText: 'Original files and edits stay intact',
    rebuildTitle: 'Rebuild derived data?',
    rebuildExplain:
      'Search and thumbnails will be recreated. No files or personal edits will change.',
    rebuildStart: 'Rebuild',
    rebuilding: 'Rebuilding search and thumbnails',
    rebuilt: 'Search and thumbnails rebuilt',
    json: 'Export game details',
    jsonText: 'Review JSON output',
    jsonTitle: 'Export details as JSON',
    jsonExplain: 'Share a copy of game details without ROMs, media or system files.',
    jsonSave: 'Save copy',
    jsonSaved: 'Game details saved',
    about: 'About & diagnostics',
    aboutText: 'Version, licences and logs',
    backupsTitle: 'Catalog backups protect your edits',
    backupsText: 'Back up the whole vault separately to protect ROMs, BIOS files and media.',

    licence: 'Licence: GPL-3.0-only',
    credits: { app: 'This app', data: 'Reference data', library: 'Libraries' },
    logs: 'Logs stay on this computer.',
    showLogs: 'Show logs',
  },

  gameDatabase: {
    title: 'Game database',
    holds:
      'Names, regions and fingerprints of known games, from No-Intro, Redump and MAME lists. It helps to recognise files. The app works without it.',
    noOffer: 'No download is offered yet. You can still use a database file you already have.',
    size: 'Download size',
    source: 'Source',
    sent: 'Downloading asks for that one file. Nothing about your games is sent.',
    download: 'Download',
    resume: 'Continue download',
    downloading: 'Downloading the game database',
    progress: (done: number, total: number) => `${bytes(done)} of ${bytes(total)}`,
    stop: 'Stop',
    useFile: 'Use a downloaded file',
    notNow: 'Not now',
    installed: 'Installed',
    version: (version: string, size: number) => `${version} · ${bytes(size)}`,
    remove: 'Remove',
    removeTitle: 'Remove the game database?',
    removeExplain: 'Games keep their titles and matches. Later imports are not matched against it.',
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
