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
  ExcludedFiles,
  Field,
  FileStatus,
  ImportBlocker,
  Loss,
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
    steps: ['Source', 'Review import'],

    where: 'Where are your games?',
    whereText: 'Import copies into your vault. The original files stay where they are.',
    choose: 'Choose a source',
    folder: 'Local folder',
    folderText: 'Choose a folder on this computer or a drive.',
    file: 'Game file',
    fileText: 'Choose one game.',
    readOnly: 'Read-only scan',
    nothingChosen: 'No source chosen',
    nothingChosenText: 'Choose a card, folder or file, or drop one on this window.',
    untouched: 'Originals stay untouched',
    untouchedText: 'Only files you approve will be copied into the vault.',
    mediaFolder: 'Separate media folder',
    addMediaFolder: 'Add a separate media folder',
    removeMediaFolder: 'Remove the media folder',
    scan: 'Scan source',

    scanning: (source: string) => `Scanning ${source}`,
    scanText: 'Checking games, related media and system files. No files have been copied.',
    found: (systems: number, games: number) =>
      `${count(systems, 'system')} · ${count(games, 'game')} found so far`,
    cancelScan: 'Cancel scan',
    problems: {
      source_empty: {
        title: 'Nothing found',
        text: 'Choose a folder that contains game files or a prepared library.',
      },
      source_unreadable: {
        title: 'Cannot read this location',
        text: 'Allow access to this folder or reconnect the drive.',
      },
      source_in_vault: {
        title: 'This is the open vault',
        text: 'Choose the original games folder outside your vault.',
      },
    } as Partial<Record<ApiError['kind'], { title: string; text: string }>>,
    unchanged: 'Your files are unchanged.',
    another: 'Choose another source',
    retry: 'Retry',

    question: (open: number) => (open === 1 ? 'Which system is this?' : 'Which systems are these?'),
    moreSpace: (missing: number) => `You need ${bytes(missing)} more space`,
    ready: (games: number) => `${count(games, 'game')} ready to import`,
    known: 'Already in your vault',
    nothing: 'No games included',
    change: 'Change source',
    gamesOnly: 'Game files only',
    gamesOnlyText: (product: string) =>
      `${product} libraries cannot be read in this version. These stay at the source:`,

    gamesFound: 'Games found',
    group: (name: string, games: number) => `${name} · ${count(games, 'game')}`,
    here: (games: number) => `${number(games)} already here`,
    systemOf: (folder: string) => `System of ${folder}`,
    changeSystem: 'Change system',
    changeSystemOf: (folder: string) => `Change the system of ${folder}`,
    chooseSystem: 'Choose system',
    suggested: 'Suggested',
    allSystems: 'All systems',
    use: (system: string) => `Use ${system}`,
    leaveOut: 'Leave out',

    layout: 'Layout',
    evidence: 'Recognised by',
    otherFiles: 'Other files',
    videos: 'Videos',
    files: (files: number, size: number) => `${count(files, 'file')} · ${bytes(size)}`,
    systemFiles: 'System files',
    settings: 'Emulator settings',
    andMore: (more: number) => ` and ${number(more)} more`,
    staysBehind: 'Stays at the source',
    excluded: {
      login: 'Can hold a login',
      unknown_type: 'Unknown file type',
      unreadable: 'Cannot be read',
      left_out: 'Left out by you',
    } satisfies Record<ExcludedFiles['reason'], string>,
    keepCard: 'Keep your original card',
    saves: (files: number, place: string) =>
      files === 1
        ? `1 saved game was found. It stays on ${place} and will not be copied.`
        : `${number(files)} saved games were found. They stay on ${place} and will not be copied.`,
    artwork: 'Media folder included',
    artworkText: 'Uncertain matches go to Needs attention.',

    destination: 'Destination',
    vaultFolder: 'Vault folder',
    whichVault: 'Your vault holds its own copy of every game. Choose an empty folder for it.',
    chooseVault: 'Choose vault folder',
    otherVault: 'Choose another folder',
    plan: 'Import plan',
    newGames: 'New games',
    existing: 'Already here',
    leftOut: 'Left out',
    space: 'Space needed',
    free: 'Free space',
    noSpace: 'Not enough space',
    noSpaceFirst: 'Choose a vault folder on another drive.',
    noSpaceLater: 'Leave out some systems or the videos.',
    promise: 'Keep personal edits. Skip matching files.',
    blocked: {
      question: 'Choose a system for each folder, or leave it out.',
      no_vault: 'Choose a folder for your vault first.',
      busy: 'Another copy is still running. Start this one when it is finished.',
    } as Partial<Record<ImportBlocker, string>>,
    start: 'Start import',
  },
  operation: {
    title: {
      import: 'Importing and checking',
      export: 'Exporting and checking',
      stopped: 'Copy stopped',
    },
    from: (place: string, product: string) => `${place} · ${product}`,
    percent: (percent: number) => `${percent}%`,
    announce: (percent: number) => `${percent}% checked`,
    left: (seconds: number) => {
      if (seconds < 60) return 'under a minute left'
      if (seconds < 3600) return `about ${count(Math.round(seconds / 60), 'minute')} left`
      return `about ${count(Math.round(seconds / 3600), 'hour')} left`
    },
    system: 'System',
    checked: 'Checked',
    of: (done: number, total: number) => `${bytes(done)} of ${bytes(total)}`,
    lastFile: 'Last checked file',
    remaining: 'Still to copy',
    safe: 'Checked files are safe',
    resume: 'Continue from the last checked file',
    resumeText: 'The same location will be checked again before copying.',
    continue: 'Continue',

    discard: 'Discard unfinished work',
    discardTitle: 'Discard unfinished work?',
    discardText: 'Temporary copies will be removed. Completed files stay where they are.',
    discardFiles: (files: number, size: number) =>
      `${count(files, 'temporary copy', 'temporary copies')} · ${bytes(size)}`,
    discardYes: 'Discard',

    done: {
      import: (games: number) => `${count(games, 'game')} imported and checked`,
      export: (games: number) => `${count(games, 'game')} exported and checked`,
    },
    partial: {
      import: 'Import only partly finished',
      export: 'Export only partly finished',
    },
    partialText: (added: number, all: number) =>
      `${number(added)} of ${count(all, 'game')} are in your vault.`,
    discarded: 'Unfinished work discarded',
    failed: (files: number) => `${count(files, 'file')} could not be copied`,
    safeSource: 'Original files are safe',
    safeSourceText: 'The source is unchanged. Back up the whole vault on another drive.',
    keepCard: 'Keep your original card',
    saves: (files: number, place: string) =>
      files === 1
        ? `1 saved game stays on ${place}. Keep that card.`
        : `${number(files)} saved games stay on ${place}. Keep that card.`,
    afterExport: 'After export',
    untouched: 'Saved games and unrelated files were left untouched.',
    result: 'Result',
    added: 'Games added',
    written: 'Files written',
    updated: 'Files updated',
    identical: 'Already identical',
    ended: 'Ended',
    skipped: (items: number) => `Skipped · ${number(items)}`,
    renamed: (items: number) => `Renamed · ${number(items)}`,
    losses: (items: number) => `Not shown at the destination · ${number(items)}`,
    lossOf: {
      edit: 'Personal edit',
      field: 'Detail',
      media: 'Media',
      renamed: 'File name',
    } satisfies Record<Loss['kind'], string>,
    more: (items: number) => `${number(items)} more are in the saved report.`,
    help: 'Games not showing up?',
    all: 'All reports',
    view: 'View imported games',
    finish: 'Done',

    save: 'Save report',
    saveText: 'Choose what the file may contain.',
    full: 'With names',
    fullText: 'For yourself. Holds paths, file names and game titles.',
    anonymous: 'Without names',
    anonymousText: 'For sharing. Leaves out names, paths and game titles.',
    fileName: (kind: Operation['kind'], day: string) => `${kind}-report-${day}.txt`,
    saved: 'Report saved',

    closeTitle: 'Stop copying and close?',
    closeText: 'Checked files are kept. You can continue the next time you open the app.',
    keepCopying: 'Keep copying',
    stopAndClose: 'Stop and close',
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
