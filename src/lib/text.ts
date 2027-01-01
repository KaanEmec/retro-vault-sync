// Every word the app shows, in one place.
//
// Agreed words: Import copies into the vault, Export makes a library elsewhere. Location is where
// files land, Format is the software that reads them. Verified passed a check, Included belongs to
// this export only, Missing means that something expected isn't there, and Unknown is an answer.
// Leave out is the choice, and Left out its result. A backup is always called that. Media are all
// kinds together, and a picture is one image.
// Never promise that a game will start.
//
// `common`, `status` and `media` are shared. Every screen has its own part below.

import { bytes, count, number } from './format'
import type {
  ApiError,
  AppInfo,
  ArcadeSet,
  CheckResult,
  DestinationProblem,
  ExportWarning,
  GameList,
  ListRule,
  ExcludedFiles,
  Field,
  FileStatus,
  ImportBlocker,
  ImportRoute,
  ImportRule,
  KindRule,
  KnownValue,
  MatchVerdict,
  Later,
  LibraryPart,
  MediaType,
  Operation,
  OtherLibrary,
  PlannedFileState,
  QuestionKind,
  Recognised,
  SaveKind,
  SavesFound,
  SortKey,
  Stopped,
  SystemFileCondition,
} from './types'

/** `a, b and c`. */
const list = (parts: string[]) =>
  parts.length > 1 ? `${parts.slice(0, -1).join(', ')} and ${parts.at(-1)}` : (parts[0] ?? '')

/** The first few names of files. */
const some = (names: string[]) =>
  names.length > 4 ? `${names.slice(0, 4).join(', ')} and ${names.length - 4} more` : list(names)

/** A launcher in a folder, with its place when that is another one. */
const launcher = ({ name, place }: OtherLibrary) => (place ? `${name} in ${place}` : name)

/** What a backup doesn't have yet. */
const added = ({ games, pictures, systemFiles }: Later) => [
  ...(games ? [count(games, 'game')] : []),
  ...(pictures ? [count(pictures, 'media file')] : []),
  ...(systemFiles ? [count(systemFiles, 'system file')] : []),
]

const statuses: Record<FileStatus, string> & { discMissing: string } = {
  verified: 'Verified',
  missing: 'Missing',
  changed: 'Changed',
  unknown: 'Unknown',
  discMissing: 'Disc missing',
}

/** An arcade game is verified only when its content is a set of a list. */
const sets: Record<ArcadeSet, string> = {
  content: statuses.verified,
  name: 'Known by name',
  none: 'In no list',
}

const status = {
  ...statuses,
  of: (status: FileStatus, missingDisc: number | null, set: ArcadeSet | null) =>
    missingDisc
      ? statuses.discMissing
      : status === 'verified' && set
        ? sets[set]
        : statuses[status],
  setText: {
    content: 'The content is that of a set in an arcade list',
    name: 'An arcade list has a set with this file name. Whether the content is the same isn’t proven',
    none: 'No list has an arcade set with this file name',
  } satisfies Record<ArcadeSet, string>,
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
  revision: 'Version',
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

/** A long value, such as a description, shortened for a name or a line. */
const cut = (value: string) => (value.length > 40 ? value.slice(0, 38) + '…' : value)

const errors: Partial<Record<ApiError['kind'], string>> = {
  io: 'A file could not be read or written',
  disk_full: 'The drive is full',
  catalog: 'The catalog could not be read or written',
  drive_offline: 'The drive is not connected',
  destination_offline: 'The drive is not connected',
  vault_missing: 'There is no vault in this folder',
  source_changed: 'This source has changed',
}

export const text = {
  common: {
    steps: 'Steps',
    app: 'Retro Vault Sync',
    version: (version: string) => `Version ${version}`,
    cancel: 'Cancel',
    close: 'Close',
    clear: 'Clear',
    undo: 'Undo',
    unknown: 'Unknown',
    missing: 'Missing',
    loading: 'Loading',
    retry: 'Try again',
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
    import: 'Import',
    export: 'Export',
    exportSome: (games: number) => `Export · ${number(games)}`,
    exportWaiting: (destinations: number) => `Export · ${number(destinations)} waiting`,
    copying: 'Copying',
    stopped: 'Stopped',
    backToVault: 'Back to vault',
    browse: 'Browse vault',
    appearance: 'Switch appearance',
    allGames: 'All games',
    favorites: 'Favourites',
    attention: 'Needs attention',
    systemFiles: 'System files',
    systems: 'Systems',
    allSystems: 'All systems',
    tags: 'Tags',
    gameLists: 'Game lists',
    lastImport: 'Last import',
    activity: 'Activity',
    settings: 'Settings',
    size: (vault: string, size: number) => `${vault} · ${bytes(size)} of games`,
    verified: (games: number) => `${number(games)} verified`,
    keys: 'Up and down: next game · Space: select · /: search',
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
  },

  vault: {
    search: 'Find by title, version, genre, file or tag',
    filters: 'Filters',
    filtersOn: (filters: number) => `Filters · ${filters}`,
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
    addMedia: 'Add media',
    addMediaFor: (system: string) => `Add media to ${system}`,
    exportSelected: 'Export selected',
    makeList: 'Make a game list',
    makeListText: 'Name a list that starts with these games',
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
    addFavoritesText: 'Show them under Favourites',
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
      details: (games: number) => `Details filled in for ${count(games, 'game')}`,
      choices: (games: number) => `What is used changed for ${count(games, 'game')}`,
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
  manageTag: {
    open: (tag: string) => `Manage the tag ${tag}`,
    title: (tag: string) => `Tag ${tag}`,
    name: 'Name',
    merge: (tag: string) => `There is already a tag ${tag}. Both become one.`,
    rename: 'Rename',
    delete: 'Delete tag',
    deleteText: (games: number) =>
      `Deleting it takes the tag from ${count(games, 'game')}. The games stay in the vault.`,
  },
  lists: {
    title: 'Game lists',
    intro:
      'A list names games for a launcher’s collection. Tags, ticked games and the games themselves stay as they are.',
    new: 'New list',
    mine: 'My lists',
    none: 'No lists yet. Make one here, or tick games in the vault and choose Make a game list.',
    count: (list: GameList) =>
      list.broken ? 'Rule can’t be read' : list.rule ? 'By rule' : count(list.games ?? 0, 'game'),
    offers: 'From your imports',
    offerText: (source: string, games: number) => `${source} · ${count(games, 'game')}`,
    manage: (name: string) => `Rename or delete ${name}`,
    byHand: (games: number) => `${count(games, 'game')} · in your order`,
    byRule: (rule: string, games: number) => `${count(games, 'game')} · ${rule} · in title order`,
    broken:
      'This version of the app can’t read the rule of this list. You can rename or delete it.',
    empty: 'No games yet. Add some with Add to list.',
    add: 'Add to list',
    export: 'Export list',
    keys: 'To move a game, focus its row and press Alt+Up or Alt+Down.',
    up: (title: string) => `Move ${title} up`,
    down: (title: string) => `Move ${title} down`,
    remove: (title: string) => `Remove ${title} from the list`,
    moved: (title: string, at: number, of: number) => `${title} moved to place ${at} of ${of}.`,
    removed: (title: string) => `${title} removed from the list. It stays in the vault.`,
    more: (games: number) => `And ${count(games, 'more game')}.`,
    showMore: (games: number) => `Show ${number(games)} more`,
    /** Such as `Favourites, Racing tag, “night”`. */
    rule: (rule: ListRule, systemName: (id: string) => string) =>
      list(
        [
          rule.favorites ? 'Favourites' : '',
          rule.system ? systemName(rule.system) : '',
          rule.tag ? `tag ${rule.tag}` : '',
          rule.region ?? '',
          rule.status ? status[rule.status] : '',
          rule.missingMedia ? `without ${media[rule.missingMedia].toLowerCase()}` : '',
          rule.edited ? 'edited' : '',
          rule.text ? `“${rule.text}”` : '',
        ].filter(Boolean),
      ) || 'Every game',

    first: 'Create your first game list',
    handStart: 'Choose games by hand',
    ruleStart: 'Create a rule',
    newTitle: 'New game list',
    name: 'Name',
    how: 'Games',
    hand: 'Chosen by hand',
    handText: 'You choose the games and their order.',
    ticked: (games: number) => `Starts with the ${count(games, 'ticked game')}.`,
    ruleWay: 'By a rule',
    ruleText: 'Every game that matches, now and later, in title order.',
    words: 'Search words',
    system: 'System',
    anySystem: 'Any system',
    anyTag: 'Any tag',
    anyRegion: 'Any region',
    favorites: 'Favourites only',
    matches: (games: number) => `${count(games, 'game')} match now`,
    make: 'Make list',

    addTitle: (name: string) => `Add to ${name}`,
    search: 'Search vault',
    inList: 'In the list',
    shown: (shown: number, all: number) =>
      shown < all ? `Showing ${number(shown)} of ${number(all)}. Search to narrow them.` : '',
    addSome: (games: number) => (games ? `Add ${count(games, 'game')}` : 'Add to list'),

    manageTitle: (name: string) => `List ${name}`,
    rename: 'Rename',
    delete: 'Delete list',
    deleteText: 'Deleting the list deletes no game and no tag.',

    offerTitle: (name: string) => `Make a list of ${name}?`,
    offerFrom: (source: string) => `${source} had this collection. Its games are in the vault now.`,
    unresolved: (entries: number) =>
      `${count(entries, 'entry', 'entries')} ${entries === 1 ? 'leads' : 'lead'} to no game in the vault:`,
    accept: 'Make list',
    decline: 'No list',
    declineText: 'Without a list it is offered again only when the source has other games in it.',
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
    text: 'Files that only these games use go to the computer’s bin. Shared files, import sources and earlier exports stay intact.',
    files: 'Files to the bin',
    amount: (files: number, size: number) => `${number(files)} · ${bytes(size)}`,
    shared: 'Shared files that stay',
    hidden: (games: number) =>
      `${number(games)} of them ${games === 1 ? 'is' : 'are'} hidden by the search or filters.`,
    apply: 'Remove from vault',
  },

  details: {
    label: 'Game details',
    addFavorite: 'Add to favourites',
    dropFavorite: 'Remove from favourites',
    edit: 'Edit details',
    locateDisc: (disc: number) => `Locate disc ${disc}`,
    locateFile: 'Locate file',
    compare: 'Compare versions',
    reviewMatch: 'Review match',
    addTag: 'Tag',
    addTagLabel: 'Add tag',
    removeTag: (tag: string) => `Remove ${tag}`,
    moreFor: (title: string) => `More for ${title}`,
    editTags: 'Edit tags',
    showInFolder: 'Show in folder',
    noFile: 'No file of this game is in the vault.',
    exportGame: 'Export game',

    metadata: 'Metadata',
    filled: (present: number, all: number) => `${present} / ${all}`,
    cleared: 'Cleared',
    moreDetails: 'More details',
    yourEdits: 'Edited by you',
    takenFrom: (database: string) => `From ${database}, accepted by you`,
    noSource: 'Without a named source',
    /** The game database that filled in a value, or the site that gave it to a scraper's cache,
     *  and the day. */
    providedBy: (site: string, day: string | null) =>
      day ? `From ${site}, ${day}` : `From ${site}`,
    yes: 'Yes',
    no: 'No',

    files: 'ROM files',
    discs: (found: number, all: number) =>
      found === all ? count(all, 'disc') : `${found} of ${count(all, 'disc')}`,
    checked: (time: string) => `Checked ${time}`,
    notChecked: 'Not checked yet',
    source: 'Source',
    knownGood: 'Known good copy',
    recognisedBy: {
      sha1: 'Recognised by its content',
      md5: 'Recognised by its content',
      crc32: 'Recognised by its content',
      serial: 'Recognised by its serial number',
      name: 'Recognised by its file name',
      answer: 'Recognised by your answer',
    } satisfies Record<Recognised['by'], string>,
    databases: {
      'no-intro': 'No-Intro',
      redump: 'Redump',
      mame: 'MAME',
      arcade: 'Arcade list',
    } as Record<string, string>,
    knownByName: 'Known by its file name only',
    otherVersion: 'The archive differs from the set in this list:',
    lacksFiles: (...files: string[]) => `${count(files.length, 'file')} missing: ${some(files)}`,
    otherContent: (...files: string[]) =>
      `${count(files.length, 'file')} with other content: ${some(files)}`,
    needsParent: (set: string) => `Other files belong to its parent set, ${set}.zip`,
    notCompared: 'Its content couldn’t be compared with the list.',
    inList: (field: KnownValue['field'], value: string) => `${fields[field]} in the list: ${value}`,
    useTitle: 'Use this title',
    notRecognised: 'Not recognised',
    notRecognisedText: 'No list has an entry for this game. Its name comes from the source.',
    noDatabase: 'No game database installed',
    noDatabaseText: 'The name comes from the source and its files.',
    relatedFiles: 'Related system files',

    media: 'Media',
    previous: 'Previous media',
    next: 'Next media',
    preview: (kind: string) => `Preview ${kind.toLowerCase()}`,
    missingKind: (kind: string) => `${kind} missing`,
    unreadable: (kind: string) => `${kind} can’t be shown`,
    disc: (disc: number) => `Disc ${disc}`,
    open: (kind: string) => `Open ${kind.toLowerCase()}`,
    booklet: 'Instruction booklet',
    addFile: 'Add file',
    manage: 'Manage',
    main: 'Main',

    play: 'Play video',
    ownPlayer: 'Open in your player',
    noPlayback: 'This video can’t be played here',

    manageTitle: 'Manage media',
    kind: 'Kind',
    addAnother: 'Add a file',
    addText: 'The vault keeps an independent copy.',
    useScreenshot: 'Use screenshot as cover',
    keepBoth: 'Keep both pictures in the vault.',
    refused: 'This file can’t be used',
    chooseOther: 'Choose another file',
    added: 'Added to the vault',

    previousPicture: 'Previous picture',
    nextPicture: 'Next picture',
    position: (picture: number, all: number) => `${picture} of ${all}`,
    useAsMain: 'Use as main',
    useAsCover: 'Use as cover',
  },
  editDetails: {
    title: 'Edit details',
    intro: (file?: string) =>
      'Edits stay in your vault.' + (file ? ` The file name stays ${file}.` : ''),
    original: (value: string, source: string | null) =>
      `Original: ${value}` + (source ? ` · ${source}` : ''),
    noOriginal: 'The source has no value.',
    cleared: 'Cleared.',
    useOriginal: 'Use original',
    useOriginalOf: (field: string) => `Use original for ${field.toLowerCase()}`,
    useAll: 'Use original values',
    moreFields: 'More fields',
    save: 'Save changes',
    titleNeeded: 'Enter a title',
    badDate: 'Enter a year such as 1998, or a date such as 1998-10-03',
    badPlayers: 'Enter a number such as 1, or a range such as 1-4',
    notSaved: 'Your changes are not saved',
    discardTitle: 'Discard changes?',
    discardText: 'Your unsaved edits will be lost.',
    keep: 'Keep editing',
    discard: 'Discard',
    discardAll: (titles: string) => `Your unsaved edits will be lost: ${titles}.`,
    discardAndClose: 'Discard and close',
  },
  // Choosing among a game's pictures and values (J22.8).
  choose: {
    pictures: (kind: string, all: number) => `${kind} · ${all} pictures`,
    picture: (kind: string, at: number, all: number, about: string) =>
      `${kind} ${at} of ${all}` + (about ? ` · ${about}` : ''),
    removePicture: (name: string) => `Remove ${name.charAt(0).toLowerCase()}${name.slice(1)}`,
    inUse: 'In use',
    inUseName: ' · in use',
    inUseLine: 'In use:',
    madeSmaller: 'Made smaller by Skyscraper',
    smaller: 'Made smaller',
    yours: 'Edited by you',
    yoursAdded: 'Added by you',
    values: (field: string, all: number) => `${field} · ${all} values`,
    open: (field: string, all: number) => `${field} · ${all} values · choose`,
    openRemoved: (field: string) => `${field} · undo a removal`,
    removeValue: (field: string, from: string, value: string) =>
      `Remove ${field.toLowerCase()} from ${from} · ${cut(value)}`,
    nowInUse: (name: string) => `${name} is in use now.`,
    inUseAgain: (name: string) => `${name} is in use again.`,
    others: 'The others stay beside it.',
    removed: (name: string, now: string | null) =>
      `${name} removed.` + (now ? ` ${now} is in use now.` : ''),
    removedPicture:
      'Undo works until you close the app. Then the vault’s copy goes to the computer’s bin. A later import or lookup doesn’t bring it back.',
    removedValue:
      'Undo works until you close the app. A later import or lookup doesn’t bring it back.',
    back: (name: string) => `${name} is back.`,
    valueInUse: (field: string, from: string) => `${field} from ${from} is in use now.`,
    valueOther: 'The other value stays beside it.',
    valueAgain: (field: string, value: string) => `${field}: “${cut(value)}” is in use again.`,
    valueRemoved: (field: string, from: string) => `${field} from ${from} removed.`,
    valueBack: (field: string, from: string) => `${field} from ${from} is back.`,
    undone: (what: string) => `Undone. ${what}`,
    undo: (what: string) => `Undo · ${what}`,
    // For ticked games.
    menu: 'Choose what is used',
    menuText: 'Use the picture or detail from one library or region',
    title: (games: number) => `Choose what ${count(games, 'game')} ${games === 1 ? 'uses' : 'use'}`,
    intro:
      'Where a ticked game has one that fits, it uses that one from now on. Nothing is removed: the others stay beside it, and you can still change each game.',
    kind: 'Picture or detail',
    from: 'Use the one from',
    region: (region: string) => `Region · ${region}`,
    changes: 'Changes',
    noChanges: 'None',
    /** The first few names, and how many more. */
    named: (games: number, names: string, more: number) =>
      `${count(games, 'game')} · ${names}` + (more ? ` and ${more} more` : ''),
    games: (games: number) => count(games, 'game'),
    already: 'Use it already',
    own: 'You chose one yourself · stay',
    none: 'Have none · stay as they are',
    nothing: (what: string) => `None of the ticked games has a ${what.toLowerCase()}`,
    apply: (games: number) => (games ? `Use it for ${count(games, 'game')}` : 'Nothing to change'),
    applied: (games: number, what: string, from: string) =>
      `${count(games, 'game')} now ${games === 1 ? 'uses' : 'use'} the ${what.toLowerCase()} from ${from}.`,
    appliedBack: 'Back as it was. The ticked games use what they used before.',
    /** The games that stay as they are, if any. */
    unchanged: (own: number, none: number) => {
      const games = [
        own && `${count(own, 'game')} where you chose one yourself`,
        none && `${count(none, 'game')} with none`,
      ].filter(Boolean)
      return games.length ? `Unchanged: ${games.join(', ')}.` : ''
    },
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
    backup: (games: number, later: Later | null, beforeRestore: boolean) => {
      const missing = later && [
        ...(later.changes ? [count(later.changes, 'later change')] : []),
        ...added(later),
      ]
      return [
        ...(beforeRestore ? ['Before a restore'] : []),
        count(games, 'game'),
        !missing
          ? 'later changes unknown'
          : missing.length
            ? `${list(missing)} not in it`
            : 'nothing added or edited since',
      ].join(' · ')
    },
    newer: 'Newer vault version',
    newerText: (vault: string, schema: number) =>
      `Update Retro Vault Sync before opening ${vault}. Its catalog has version ${schema}, which this app can’t read. Nothing in the vault was changed.`,
    inUse: 'Vault in use',
    inUseText: (vault: string) =>
      `${vault} is open in another window or on another computer. Close it there and try again.`,
    inUseStill: 'The vault is still open elsewhere.',

    restore: 'Restore this backup?',
    restoreText: (date: string) =>
      `${date}. Titles, edits and links go back to what they were in this backup.`,
    restoreLoss: (later: Later | null) => {
      if (!later) return 'Later edits may be lost. Games added since leave the library.'
      const { changes } = later
      const gone = added(later)
      return (
        [
          changes &&
            `${count(changes, 'later edit or answer', 'later edits and answers')} will be lost.`,
          gone.length &&
            `Added since and no longer in the library: ${list(gone)}. The files stay in the vault’s folder.`,
        ]
          .filter(Boolean)
          .join(' ') || 'Nothing was added or edited since.'
      )
    },
    restoreUndo: 'The present catalog joins the list of backups, so you can go back to it.',
    restoreFiles: 'This cannot bring back missing game or media files.',
    restoreNow: 'Restore backup',
  },
  systemFiles: {
    title: 'System files',
    intro: 'BIOS, firmware, support files and emulator settings.',
    backToExport: 'Back to the export',
    kind: 'File type',
    condition: 'Condition',
    allKinds: 'All types',
    allConditions: 'All conditions',
    groups: { bios: 'BIOS', firmware: 'Firmware', support: 'Support', settings: 'Settings' },
    entries: (entries: number) => count(entries, 'entry', 'entries'),
    noMatch: 'No matching files',
    tryOther: 'Try a different system or type.',
    clear: 'Clear filters',
    none: 'No system files yet',
    noneText: 'Import brings the BIOS files and settings it finds.',
    requirement: 'Requirement',
    system: 'System',
    emulator: 'Emulator',
    region: 'Region',
    names: 'Accepted files',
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
    leftOut: 'Left out of imports, because it can hold a login',
    linked: (games: number) => count(games, 'linked game'),
    showAll: (games: number) => `Show all ${number(games)} games`,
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
    searching: 'Looking for missing files',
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
    intro:
      'Files with a problem, uncertain matches and new values. Tick several to answer them at once.',
    showIgnored: (items: number) => `Show ignored · ${number(items)}`,
    undo: 'Undo last action',
    backToGame: 'Back to the game',
    showAll: 'Show everything',
    settleTitle: (items: number) => `The app can answer ${count(items, 'question')} for you`,
    settleText:
      'The files carry the name of a game in your vault, or a game shows them already. You can undo it.',
    settle: (items: number) => `Answer ${number(items)}`,
    search: 'Search this list',
    nothingFits: 'Nothing fits this search.',
    type: 'Type',
    everyType: (items: number) => `Every type · ${number(items)}`,
    shows: 'What it shows',
    showsAny: 'Any picture or video',
    detail: 'Detail',
    everyDetail: 'Every detail',
    system: 'Console',
    everySystem: 'Every console',
    noSystem: 'No console',
    list: 'Files and questions',
    sort: { name: 'Name', type: 'Type', system: 'Console', detail: 'What', source: 'Source' },
    answerColumn: 'Answer',
    select: (name: string) => `Select ${name}`,
    selectAll: 'Select everything in this list',
    rows: (rows: number, items: number) =>
      rows === items ? count(rows, 'line') : `${count(rows, 'line')}, ${count(items, 'item')}`,
    picked: (items: number) => `${number(items)} selected`,
    clear: 'Clear selection',
    bulk: 'Answers for the selection',
    locateFew: (games: number, title: string) =>
      games > 1 ? `${title} and ${count(games - 1, 'other game')}` : title,
    linkTo: 'Link to a game',
    deleteSome: (files: number) => `Delete ${count(files, 'file')}`,
    deleteTitle: (files: number) => `Delete ${count(files, 'file')} without a game?`,
    deleteText:
      'They go to the computer’s bin. Undo can’t bring them back, but the bin can. A later import leaves them out, unless it finds their game.',
    deleteApply: 'Delete',
    linkTitle: (items: number) => `Link ${count(items, 'file')} to a game`,
    acceptSome: (items: number) => `Accept ${number(items)}`,
    rejectSome: (items: number) => `Reject ${number(items)}`,
    useCurrentSome: (items: number) => `Use ${count(items, 'current file')}`,
    ignoreSome: (items: number) => `Ignore ${number(items)}`,
    restoreSome: (items: number) => `Stop ignoring ${number(items)}`,
    inOrder: 'Everything is in order',
    inOrderText: 'No file problems and no open questions.',
    onlyIgnored: (items: number) => `Nothing left but ${count(items, 'ignored item')}`,
    moreFiles: (files: number) => `and ${count(files, 'more file')}`,
    ignore: 'Ignore',
    restore: 'Stop ignoring',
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
    whichGame: 'Which game does it belong to?',
    findGame: 'Find a game',
    noGame: 'No matching games',
    moreGames: (games: number) => `${number(games)} more. Type more of the title.`,
    groups: {
      'file-name-match': {
        title: 'Suggested matches',
        accept: 'Accept match',
        reject: 'Not this game',
      },
      field: {
        title: 'Incoming changes',
        accept: 'Use incoming',
        reject: 'Keep mine',
      },
      'better-detail': {
        title: 'Better details',
        accept: 'Use better details',
        reject: 'Keep mine',
      },
      media: {
        title: 'Incoming pictures',
        accept: 'Use new picture',
        reject: 'Keep mine',
      },
      save: {
        title: 'Saves changed at two places',
        accept: 'This copy is newer',
        reject: 'Keep the newest as it is',
      },
      'unmatched-media': {
        title: 'Artwork without a game',
        accept: 'Link to this game',
        reject: 'Delete',
      },
    } satisfies Record<QuestionKind, object>,
  },
  import: {
    title: 'Import',
    steps: {
      source: 'Source',
      what: 'What to import',
      games: 'Choose games',
      matches: 'Check matches',
      rules: 'Import rules',
      compare: 'Compare',
      summary: 'Review import',
    },
    back: 'Back',
    next: 'Continue',
    start: 'Start import',
    nothingYet: 'Nothing is copied yet.',
    room: (needed: number, free: number) => `${bytes(needed)} of ${bytes(free)} free`,
    tooMuch: (needed: number, missing: number) =>
      `${bytes(needed)} needed, ${bytes(missing)} too much`,

    // 1. Source
    where: 'Where are your games?',
    whereFor: (name: string) => `Where is the media for ${name}?`,
    whereText: 'Your originals are only read, never changed.',
    sources: 'Sources',
    folder: 'Local folder',
    folderText: 'Choose a folder on this computer or a drive.',
    file: 'Game file',
    fileText: 'Choose one game.',
    drop: 'Or drop a folder or file on this window.',
    skyscraper: 'Skyscraper cache',
    skyscraperText: 'Media and details that Skyscraper found. No game is added.',
    mediaFolder: 'Separate media folder',
    addMediaFolder: 'Add a separate media folder',
    removeMediaFolder: 'Remove the media folder',
    database: 'Add the game database?',
    databaseText:
      'It lets the app say how sure a match is. Nothing about your games is sent. Settings has it too.',
    download: (size: number) => `Download · ${bytes(size)}`,
    databaseAdded: 'Game database added. Matches say how sure they are.',
    databaseArrived: 'The game database is ready',
    databaseArrivedText: 'This reading began without it. Read again to use it.',
    readAgain: 'Read again with the game database',
    scanning: (source: string) => `Reading ${source}`,
    found: (systems: number, games: number) =>
      `${count(systems, 'system')} and ${count(games, 'game')} found`,
    cancelScan: 'Cancel',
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
    whereIs: {
      games: 'Where are the games?',
      artwork: 'Where is the artwork?',
    },
    whereIsText: (configured: string) =>
      `The settings of this library name ${configured}. That folder is not on this computer.`,
    whereAreGamesText: (configured: string, games: number) =>
      games === 1
        ? `This library keeps 1 game in ${configured}. It can’t be found there on this computer.`
        : `This library keeps ${count(games, 'game')} in ${configured}. They can’t be found there on this computer.`,
    /** The folder is here, but not in what the person chose. */
    gamesOutsideText: (configured: string, games: number) =>
      `This library keeps ${count(games, 'game')} in ${configured}. That is outside the folder you chose, so nothing there was read yet.`,
    linkTo: (folder: string) => `It is a link to ${folder}`,
    chooseFolder: 'Choose folder',
    useFolder: 'Use this folder',
    withoutArtwork: 'Go on without artwork',
    withoutGames: 'Go on without these games',
    unchanged: 'Your files are unchanged.',
    another: 'Choose another source',
    retry: 'Retry',

    // 2. What to import
    question: (source: string) => `What do you want from ${source}?`,
    holds: (systems: number, games: number, lists: number) =>
      [
        count(systems, 'system'),
        count(games, 'game'),
        ...(lists ? [count(lists, 'game list')] : []),
      ].join(', '),
    only: (name: string) => `Only for ${name}.`,
    selectedGames: (games: number) => count(games, 'selected game'),
    wholeVault: 'Import for the whole vault instead',
    format: (product: string, version: string | null) =>
      version ? `${product} ${version}` : product,
    evidence: (...evidence: string[]) => `Recognised by ${evidence.join(', ')}`,
    others: 'Other launchers here',
    other: (other: OtherLibrary) => `Also recognised here: ${launcher(other)}`,
    otherText: (other: OtherLibrary) =>
      other.canRead
        ? 'Its game lists, favourites and artwork are not part of this reading.'
        : 'Its libraries cannot be read in this version.',
    readOther: (other: OtherLibrary) => `Read ${launcher(other)} instead`,
    bar: {
      new: 'New',
      notInVault: 'Not in your vault',
      inVault: 'In your vault',
      familiar: 'Look familiar',
    },
    routes: 'What to import',
    everything: 'Everything',
    everythingText: 'All new games with their media and details',
    part: 'Only a part',
    partText: 'Pick systems, game lists or single games',
    partTextNoLists: 'Pick systems or single games',
    media: 'Media and details for games I have',
    mediaText: 'No game is added',
    games: (games: number) => count(games, 'game'),
    settings: 'Settings',
    folderQuestion: (folder: string) => `Which system is “${folder}”?`,
    folderExamples: (games: number, ...examples: string[]) =>
      `${count(games, 'game')}, for example ${examples.join(', ')}`,
    foundBy: (reason: string) => `Found: ${reason}`,
    artworkQuestion: (name: string, folder: string) => `What does ${name} of “${folder}” show?`,
    artworkFiles: (files: number) => `${count(files, 'picture')}. Your answer is for all of them.`,
    kindOf: (name: string, folder: string) => `Kind of ${name} of ${folder}`,
    chooseArtwork: 'Choose a kind',
    use: (system: string) => `Use ${system}`,
    systemOf: (folder: string) => `System of ${folder}`,
    chooseSystem: 'Choose a system',
    leaveOut: 'Leave it out',
    suggested: 'Suggested',
    allSystems: 'All systems',
    rules: {
      fill: 'Fill gaps only',
      overwrite: 'Overwrite all',
      ask: 'Ask me each time',
      per_kind: 'Custom rules',
    } satisfies Record<ImportRule, string>,
    noKinds: 'No media or details',
    editRules: 'Edit rules',
    onlyKinds: (...kinds: string[]) => `Only ${list(kinds)}`,
    videos: 'Videos',
    leftOut: 'Left out',
    unmatched: 'Artwork of games that aren’t here',
    unmatchedText: (files: number) =>
      `${count(files, 'file')}. If they come along, they wait in Needs attention until their game arrives.`,
    familiar: (games: number) => `${count(games, 'game')} look familiar`,
    familiarText: 'Same name, but another file. They come in as games of their own.',
    checkThem: 'Check them',
    sortedOut: 'Familiar games are sorted out',
    lookAgain: 'Look again',
    saves: (place: string) =>
      `Saved games on ${place} are copied into the vault too. Nothing there changes.`,
    saveStates: (states: number) => `Copy the ${count(states, 'save state')} too`,
    saveStatesText:
      'Save states can take several MB each. Battery saves and memory cards always come.',
    skyscraperFound:
      'Skyscraper keeps the checksum of each game, so only the very same file is taken without asking. It doesn’t record how its sites found a game.',
    skyscraperSmaller:
      'Skyscraper may have made its pictures smaller. They never replace a picture you have.',
    gamesOnly: 'Game files only',
    gamesOnlyText: (product: string, ...items: string[]) =>
      `${product} libraries cannot be read in this version. ${list(items)} stay at the source.`,
    restored: (files: number) => `${count(files, 'file')} to put back`,
    restoredText: 'Your vault lacks them. This collection has them.',
    otherFiles: 'Other files',
    otherFilesText: (systemFiles: number, settings: number, behind: number) =>
      [
        systemFiles && count(systemFiles, 'system file'),
        settings && count(settings, 'emulator setting'),
        behind && `${count(behind, 'file')} ${behind === 1 ? 'stays' : 'stay'} at the source`,
      ]
        .filter(Boolean)
        .join(' · '),
    show: 'Show',
    systemFiles: 'System files',
    emulatorSettings: 'Emulator settings',
    andMore: (more: number) => ` and ${number(more)} more`,
    staysBehind: 'Stays at the source',
    excluded: {
      login: 'Can hold a login',
      key: 'Keys of encrypted games',
      unknown_type: 'Unknown file type',
      unreadable: 'Cannot be read',
      left_out: 'Left out by you',
    } satisfies Record<ExcludedFiles['reason'], string>,
    mediaFolderText: 'Uncertain matches go to Needs attention.',
    vaultFolder: 'Your vault',
    whichVault: 'Your vault holds its own copy of every game. Choose an empty folder for it.',
    chooseVault: 'Choose vault folder',
    otherVault: 'Choose another folder',
    blocked: {
      question: 'Answer the questions about your folders first.',
      no_vault: 'Choose a folder for your vault first.',
      busy: 'Another copy is still running. Start this one when it is finished.',
      nothing_new: 'There is nothing to import.',
    } as Partial<Record<ImportBlocker, string>>,
    noSpaceFirst: 'Not enough space. Choose a vault folder on another drive.',
    noSpaceLater: 'Not enough space. Choose Only a part, or leave out the videos.',

    // Import rules
    scopes: {
      everything: 'Everything',
      part: 'Only a part',
      media: 'Media & details only',
    } satisfies Record<ImportRoute, string>,
    matched: (games: number) => `${number(games)} matched`,
    newGames: (games: number) => `${number(games)} new`,
    newGameCount: (games: number) => count(games, 'new game'),
    guide: 'Rule guide',
    guideText: {
      skip: 'Leave this kind out, including for new games.',
      fill: 'Add only what’s missing.',
      beside: 'Keep your main file and store the other one too.',
      overwrite: 'Prefer the incoming version. Personal edits and chosen pictures stay.',
      ask: 'Fill gaps and compare each difference before deciding.',
    } satisfies Record<KindRule, string>,
    mediaOnly: 'Media only.',
    guideKeep:
      'Old pictures remain in the vault. A personal edit changes only when you choose its replacement in Compare.',
    ruleType: 'Kind of rule',
    rowNames: { media: 'Media type', details: 'Field' },
    planned: 'Planned',
    mixed: 'Mixed',
    include: 'Include',
    includeText: 'Bring this kind for the new games.',
    allText: 'Applies to every row on this page',
    videosOnly: 'Videos only',
    videosOnlyText: 'Skip details and all other media. Fill in missing videos.',
    videosTitle: 'Keep new games in this import?',
    videosKeep: (games: number) =>
      `${count(games, 'new game')} will still be added. Videos only skips their other media and details.`,
    videosScope: 'To add no game, choose Media and details in What to import.',
    keepGames: 'Keep game selection',
    changeScope: 'What to import',
    preset: 'Preset for media and details',
    presets: {
      custom: 'Custom rules',
      fill: 'Fill all gaps',
      overwrite: 'Overwrite all',
      ask: 'Ask me each time',
    },
    overwriteTitle: 'Overwrite across both pages?',
    overwriteText:
      'Incoming media and details are preferred where they differ. Your own edits and chosen pictures stay.',
    useOverwrite: 'Use Overwrite',
    undoRule: 'Undo last rule change',
    resetRules: 'Reset to Fill gaps',
    cancelRules: 'Cancel',
    done: 'Done',
    fileCount: (files: number) => count(files, 'file'),
    fieldCount: (fields: number) => count(fields, 'field'),
    toAsk: (questions: number) => `${number(questions)} to ask`,
    protectedChoices: (edits: number) =>
      `${count(edits, 'personal choice')} ${edits === 1 ? 'stays' : 'stay'}.`,
    keep: 'Personal edits and chosen pictures stay as they are.',
    skipNote: 'Skip applies to new games too.',
    noGamesYet: 'No games chosen yet',
    noGamesYetText: 'The numbers come with the games you choose.',
    includeKind: 'Include a kind to continue.',
    planTotal: (files: number, details: number, size: number) =>
      `${count(files, 'media file')} · ${count(details, 'detail')} · ${bytes(size)}`,
    toReview: (questions: number) => `${count(questions, 'difference')} to review`,
    replacements: (things: number) => (things ? count(things, 'replacement') : 'No replacements'),
    available: (free: number) => `${bytes(free)} free`,
    compareCount: (questions: number) => `Compare ${number(questions)}`,
    kindPages: { media: 'Media', details: 'Details' },
    allMedia: 'All media',
    allDetails: 'All details',
    positions: {
      skip: 'Skip',
      fill: 'Fill gaps',
      beside: 'Add beside',
      overwrite: 'Overwrite',
      ask: 'Ask me',
    } satisfies Record<KindRule, string>,
    differ: (games: number) => `${number(games)} differ`,

    // 3. Choose games
    choose: 'Choose games',
    views: { label: 'View', systems: 'Systems', lists: 'Lists', games: 'Games' },
    search: 'Search',
    allLists: 'All lists',
    newOnly: 'New only',
    selectShown: (games: number) => `Select all ${number(games)} shown`,
    columns: {
      system: 'System',
      name: 'Name',
      region: 'Region',
      size: 'Size',
      status: 'Status',
      inVault: 'In your vault',
      games: 'Games',
      list: 'List',
    },
    status: { new: 'New', in_vault: 'In your vault', familiar: 'Familiar' },
    ofAll: (some: number, all: number) => `${number(some)} of ${number(all)}`,
    shown: (games: number) => `${count(games, 'game')} shown`,
    noMatch: 'No game matches.',
    selected: (games: number) => `${count(games, 'game')} selected`,
    nothingSelected: 'Nothing selected',
    selectEverything: 'Select everything',
    select: (name: string) => `Select ${name}`,
    favourites: 'Favourites',
    changeSystem: (folder: string) => `Change system of ${folder}`,

    // 4. Check matches
    matches: 'Are these the same games?',
    matchesText: 'What you accept gets the media and details. Nothing else is touched.',
    checking: 'Do you have these already?',
    checkingText: 'What you accept isn’t added twice. It only brings its media.',
    matchBar: {
      same: 'Same file',
      accepted: 'Accepted',
      open: 'To check',
      notSame: 'Not the same',
    },
    verdicts: {
      same: ['Same file', 'The contents match, so it is your game. It gets all the details.'],
      edition: ['Another edition', 'The same game from another region.'],
      cantTell: [
        'Can’t tell',
        'The name matches, but the file is different and not in the game database.',
      ],
      different: ['Different games', 'They only share a name, so they stay out.'],
    },
    noDatabase: 'Without the game database every match by name is “Can’t tell”.',
    skyscraperMatches:
      'Skyscraper doesn’t record how its sites found a game, so a name alone is never taken as sure.',
    titleOnly: 'Only the title matches',
    sameName: 'Same name, different game',
    open: (games: number) => `${number(games)} open`,
    accepted: 'Accepted',
    someAccepted: (games: number) => `${number(games)} accepted`,
    review: 'Review',
    acceptAll: 'Accept all',
    acceptAllOn: (games: number, system: string) => `Accept ${number(games)} on ${system}`,
    seeWhy: 'See why',
    wait: (games: number) => `${number(games)} open ones can wait in Needs attention`,
    asOwn: (games: number) => `${number(games)} come in as games of their own`,
    allChecked: 'All checked',
    sameGame: 'Same game',
    notSame: 'Not the same',
    isSame: 'Is this the same game?',
    whyOut: 'Why they stay out',
    backToList: 'Back to the list',
    acceptAllOpen: (games: number) => `Accept all ${number(games)}`,
    position: (at: number, all: number) => `${number(at)} of ${number(all)}`,
    why: {
      same_file: () =>
        'The contents match, only the name or the header differs. It gets all the details.',
      another_edition: (ours: string, theirs: string) =>
        `The game database knows both as this game. Yours is from ${ours}, this one is from ${theirs}. Title, region and release date stay yours.`,
      same_full_name: () =>
        'Name and region match, but the files differ. The game database doesn’t know both.',
      title_only: () => 'Only the title matches.',
      different_game: () => 'The game database lists two games with this name.',
      other_system: (ours: string, theirs: string) =>
        `Yours is for ${ours}, this one is for ${theirs}.`,
    } satisfies Record<MatchVerdict, (ours: string, theirs: string) => string>,
    verdict: {
      same_file: 'Same file',
      another_edition: 'Another edition',
      same_full_name: 'Can’t tell',
      title_only: 'Can’t tell',
      different_game: 'Different game',
      other_system: 'Different game',
    } satisfies Record<MatchVerdict, string>,
    facts: {
      system: 'System',
      region: 'Region',
      file: 'File',
      size: 'Size',
      checksum: 'Checksum',
      known: 'Game database',
    },
    yours: 'Yours',
    notNamed: 'Not named',
    onlyInList: 'Only in the list',
    notListed: 'Not listed',

    // 5. Compare
    kinds: 'Kinds',
    keepMine: 'Keep mine',
    takeNew: 'Take incoming',
    keepBoth: 'Keep both',
    from: (source: string) => `From ${source}`,
    inYourVault: 'In your vault',
    editedByYou: 'Edited by you',
    ownEdit: 'This is your own edit. It changes only if you choose the new one here.',
    sameAnswer: (more: number, kind: string) =>
      `Same answer for ${number(more)} more of ${kind.toLowerCase()}`,
    answered: (some: number, all: number) => `${number(some)} of ${number(all)} answered`,
    later: 'Defer remaining',
    decideLater: 'Decide later',
    personal: 'Your personal choice',
    keepBothText: 'Keep both leaves your main file as it is.',
    deferredText: 'What you don’t decide waits in Needs attention.',
    replaceTitle: 'Replace your personal choice?',
    replaceText: (kind: string, game: string) =>
      `Only the ${kind.toLowerCase()} of ${game} changes.`,
    previous: 'Previous',
    following: 'Next',
    nothingToCompare: 'Nothing to compare',
    empty: 'Empty',

    // 6. Summary
    way: (source: string, vault: string) => `${source} → ${vault}`,
    stats: { games: 'New games', media: 'Media files', details: 'Details', copy: 'To copy' },
    noNewGames: 'No game is added.',
    stay: (games: number, source: string) =>
      `${count(games, 'game')} ${games === 1 ? 'stays' : 'stay'} on ${source}`,
    skipped: (kinds: number) => `${count(kinds, 'kind')} left out`,
    known: (games: number) => `${count(games, 'game')} you already have`,
    summary: 'Summary',
    change: 'Change',
    systems: (systems: number) => count(systems, 'system'),
    yourSelection: 'Your selection',
    changeSelection: 'Change the selection',
    replaced: (things: number) =>
      `${count(things, 'picture or detail', 'pictures or details')} change. The old ones are kept.`,
    nothingReplaced: 'Nothing you have is replaced.',
    edits: (edits: number) => `${count(edits, 'own edit')} ${edits === 1 ? 'stays' : 'stay'}`,
    editsText: 'No rule replaces them.',
    confirmed: (matches: number) => `${count(matches, 'match', 'matches')} confirmed`,
    confirmedText: 'The others are the same file.',
    changeMatches: 'Change matches',
    notInVault: (games: number) =>
      `${count(games, 'game')} ${games === 1 ? 'isn’t' : 'aren’t'} in your vault`,
    notInVaultText: (source: string) => `They stay on ${source}.`,
    chooseFrom: 'Choose from them',
    questions: (questions: number) => `${count(questions, 'question')} for later`,
    questionsText: 'They wait in Needs attention.',
    savesStay: (place: string) => `Saved games are copied from ${place}`,
    keepCard: 'Nothing there changes. Every copy stays in the vault until you remove it.',
    alongCount: (games: number) =>
      `${count(games, 'game')} ${games === 1 ? 'comes' : 'come'} along, because a chosen game needs ${games === 1 ? 'it' : 'them'}`,
    alongNames: (...titles: string[]) =>
      titles.slice(0, 3).join(', ') +
      (titles.length > 3 ? ` and ${number(titles.length - 3)} more` : ''),
    kindFiles: (files: number, size: string) => `${count(files, 'file')} · ${size}`,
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
    comparing: 'Comparing files',
    safe: 'Checked files are safe',
    /** Why a copy ended early, and what to do next. `short` is for the list of all copies. */
    stopped: {
      person: () => ({
        short: 'stopped by you',
        title: 'You stopped this copy',
        text: 'Continue whenever you like.',
      }),
      disk_full: () => ({
        short: 'drive full',
        title: 'The drive is full',
        text: 'Free some space on the drive that this copy writes to, then continue.',
      }),
      drive_gone: (place) => ({
        short: 'location not connected',
        title: 'A location is not connected',
        text: `${place} can’t be reached. Connect the card or drive, then continue.`,
      }),
      source_changed: (message) => ({
        short: 'source changed',
        title: 'The source can’t be read as before',
        text: `${message} Bring the source back as it was and continue, or discard this copy and import again.`,
      }),
      other: (message) => ({
        short: 'did not work',
        title: 'Something did not work',
        text: `${message} Continue to try again.`,
      }),
    } satisfies Record<Stopped['reason'], (detail: string) => Record<string, string>>,
    ended: {
      title: 'This copy ended without notice',
      text: 'The app was closed, or the vault was disconnected.',
    },
    resume: 'Continue from the last checked file',
    resumeText: 'The same location will be checked again before copying.',
    continue: 'Continue',

    discard: 'Discard unfinished work',
    discardTitle: 'Discard unfinished work?',
    discardText: 'Temporary copies will be removed. Completed files stay where they are.',
    discardPlace: 'Destination',
    discardOffline: 'The destination is not connected',
    discardOfflineText:
      'A temporary copy may still be there. The next export to it removes the copy.',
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
    gamesUpdated: (games: number) => `${count(games, 'game')} of your vault updated`,
    filledIn: (details: number) => `${count(details, 'missing detail')} filled in`,
    replacedKept: (things: number) =>
      `${count(things, 'picture or detail', 'pictures or details')} replaced. The old ones are kept.`,
    later: (questions: number) => `${count(questions, 'question')} wait in Needs attention`,
    artworkLinked: (files: number) => `${count(files, 'artwork file')} found a game in your vault`,
    artworkLeftOut: (files: number) =>
      `${count(files, 'artwork file')} left out, because the game isn’t here`,
    undoLine: 'Changed your mind?',
    undoLineText: 'Possible until the next import.',
    undo: 'Undo this import',
    undoTitle: 'Undo this import?',
    undoText: (games: number, changed: number) =>
      `${games === 1 ? '1 new game leaves the vault. ' : games ? `${number(games)} new games leave the vault. ` : ''}${changed === 1 ? '1 game gets its pictures and details back as they were.' : changed ? `${number(changed)} games get their pictures and details back as they were.` : ''}`.trim(),
    editedSince: 'You edited these since the import. Undo takes the edits back too:',
    leftWithout:
      'These are left without a cover or other picture, because you removed the ones they had beside it:',
    systemFilesStay: (files: number) =>
      `${count(files, 'system file or setting', 'system files and settings')} this import added ${files === 1 ? 'stays' : 'stay'}.`,
    undoYes: 'Undo import',
    undone: 'Import undone',
    undoneText: 'Your vault is as it was before.',
    undoneSavesStay:
      'Your games are as they were before. The copies of saved games that this import brought stay in the vault.',
    savesStay: 'The copies of saved games stay in the vault.',
    safeSource: 'Original files are safe',
    safeSourceText: 'The source is unchanged. Back up the whole vault on another drive.',
    keepCard: 'Saved games are in the vault',
    keepCardToo: 'Keep your original card',
    saves: ({ files, inVault, statesLeft, place, leftOut = [] }: SavesFound) => {
      const wanted = files - statesLeft
      const missing = wanted - inVault
      const rest = [
        statesLeft ? text.saves.statesLeft(statesLeft) : '',
        leftOut.length
          ? text.operation.savesLeftOut(leftOut.slice(0, 5).join(', '), leftOut.length - 5)
          : '',
      ].filter(Boolean)
      if (!wanted) return rest.join(' ')
      const there =
        inVault === wanted
          ? `${count(wanted, 'saved game')} from ${place} ${wanted === 1 ? 'is' : 'are'} in the vault now. Nothing there changed.`
          : `${number(inVault)} of ${count(wanted, 'saved game')} from ${place} are in the vault now. ${missing === 1 ? '1 isn’t: it couldn’t be copied, or you removed its copy' : `${number(missing)} aren’t: they couldn’t be copied, or you removed their copies`}. Keep that card.`
      return [there, ...rest].join(' ')
    },
    savesLeftOut: (places: string, more: number) =>
      `These places may hold other saves, and nothing was copied from them: ${places}${more > 0 ? ` and ${number(more)} more` : ''}.`,
    afterExport: 'After export',
    untouched: 'Saved games and unrelated files were left untouched.',
    result: 'Result',
    added: 'Games added',
    written: 'Files written',
    updated: 'Files updated',
    identical: 'Already identical',
    endedAt: 'Ended',
    skipped: (items: number) => `Skipped · ${number(items)}`,
    renamed: (items: number) => `Renamed · ${number(items)}`,
    losses: (items: number) => `Not shown at the destination · ${number(items)}`,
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
    listTitle: (name: string) => `Export game list ${name}`,
    startList: 'Export the list',
    steps: ['Destination', 'Review export'],

    where: 'Where should the files go?',
    whereText: 'Choose a location for this export. Your vault stays intact.',
    location: 'Location',
    refresh: 'Look again',
    drives: { card: 'SD card', drive: 'Drive', network: 'Network share' },
    folder: 'Local folder',
    folderText: 'Choose a folder on this computer',
    network: 'Network location',
    networkText: 'Choose a share that is connected',
    offline: 'Offline',
    free: (free: number) => `${bytes(free)} free`,
    untouched: 'Files outside this location stay untouched.',
    untouchedAll: 'Files outside the chosen folders stay untouched.',
    retry: 'Retry',
    problems: {
      offline: 'Location unavailable',
      read_only: 'This location is read-only',
      in_vault: 'This folder overlaps your vault',
      in_source: 'Games were imported from this folder',
      overlap: 'This folder is already in use',
      other_program: 'This folder belongs to another program',
      ready_made: 'This is a ready-made pack',
      not_prepared: 'This card is not set up yet',
      unsupported: 'This library cannot be written yet',
    } satisfies Record<DestinationProblem, string>,
    problemText: {
      read_only: 'Unlock the card, or allow writing to this folder. Then try again.',
      in_vault: 'Choose a folder outside the vault.',
      in_source: 'The original files stay as they are. Choose another folder.',
      overlap: 'Another part of this export goes there. Choose a folder of its own.',
      other_program:
        'Steam and similar programs change their own folders alone. Choose a folder outside.',
      ready_made:
        'The layouts of such a pack depend on exactly the files that it has. Choose a RetroFE of your own.',
      not_prepared:
        'Start the handheld once with this card, so that it creates its folders. Then connect the card again.',
      unsupported: 'Choose another location. Nothing here was changed.',
    } satisfies Record<Exclude<DestinationProblem, 'offline'>, string>,
    unsupported: (product: string) =>
      `${product} was found here. Choose another location. Nothing here was changed.`,
    connectDrive: 'Connect the card or drive, then try again.',
    connect: {
      macos: 'In Finder, choose Go and then Connect to Server. Then try again.',
      windows: 'Open the share in File Explorer. Then try again.',
      linux: 'Open the share in your file manager. Then try again.',
    } satisfies Record<AppInfo['os'], string>,
    noPassword: 'Sign in there. This app never asks for the password.',
    shareMissing: 'Is the share not in the list?',

    format: 'Format',
    formatKicker: 'Library format',
    formatTitle: 'What will read this library?',
    detected: (name: string, place: string) =>
      `${name} detected on ${place}. You can change the format.`,
    detectedOpen: (name: string, place: string) =>
      `${name} detected on ${place}. Choose the version that will open it.`,
    evidence: (files: string) => `Found: ${files}`,
    others: (...others: OtherLibrary[]) =>
      `Also recognised here: ${list(others.map(launcher))}. This export writes only for the format you choose.`,
    chooseFormat: 'Choose the software that will open this folder.',
    choose: 'Choose',
    platform: 'Target platform',
    version: 'Version',
    tried: 'Tried on a real device',
    untried: 'Not tried on a real device yet',
    triedWith: (version: string, device: string) => `Tried with version ${version} on ${device}`,
    folders: 'Folders',
    foldersText: 'This launcher can keep its parts in separate folders, also on another drive.',
    parts: {
      games: 'Games',
      pictures: 'Media',
      lists: 'Game lists',
    } satisfies Record<LibraryPart, string>,
    keptElsewhere:
      'The launcher keeps these in another folder. Choose it, or they won’t show up there.',
    folderAway: 'Connect its drive, or choose a folder that exists.',
    changePart: 'Change',
    changeFolder: (part: string) => `Change the folder: ${part}`,
    pickPart: (part: string) => `Choose the folder: ${part}`,
    reset: 'Use the usual folder',
    resetFolder: (part: string) => `Use the usual folder: ${part}`,
    unsure: 'I’m not sure',
    unsureTitle: 'Which software is on the card?',
    unsureText: 'What will you play on? What name appears when it starts?',
    runsOn: {
      card: 'Handheld or console',
      windows: 'Windows',
      macos: 'macOS',
      linux: 'Linux',
      android: 'Android',
      server: 'A server',
    } as Record<string, string>,
    stillUnsure: 'Still unsure?',
    stillUnsureText:
      'Start the handheld with its card once. Reconnect the prepared card or choose another folder.',
    review: 'Review export',

    changeDestination: 'Change destination',
    checking: 'Checking the export',
    checkAgain: 'Check again',
    ready: 'Ready to export',
    warnings: 'Ready with warnings',
    upToDate: 'Already up to date',
    cameBack: (destination: string) => `Back from ${destination}`,
    favouritesBack: (games: number) => `${count(games, 'game')} with a changed favourite mark`,
    playedBack: (games: number) => `${count(games, 'game')} played there`,
    questionsBack: (changes: number) => `${count(changes, 'change')} to look at in Needs attention`,
    nothingBack: 'Nothing changed there.',
    /** `kept` such as `time played, last played`. */
    cannotBack: (destination: string, kept: string) => `${destination} can’t give back: ${kept}`,
    unreadableBack: (list: string) => `${list} can’t be read, so nothing came back from it.`,
    reviewFirst: 'Review before exporting',
    noneChosen: 'No games chosen',
    noneEligible: 'None of these games can be exported',
    over: (missing: number, folder?: string) =>
      `You need ${bytes(missing)} more space${folder ? ` in ${folder}` : ''}`,
    closeProgram: (name: string) => `Close ${name} first`,
    copyRunning: 'Another copy is still open',

    selected: (games: number) => `Games · ${number(games)} selected`,
    all: 'All',
    favorites: 'Favourites',
    none: 'None',
    find: 'Find a game',
    some: (chosen: number, total: number) => `${number(chosen)} of ${number(total)}`,
    chooseGames: (system: string) => `Choose games for ${system}`,
    noMatch: 'No matching games',
    outside: (games: number) => `${count(games, 'game')} selected outside this search. `,
    leavingOut: 'Leaving a game out never deletes it from the destination.',
    media: 'Media for new games',
    noMedia: 'The new games have no media.',
    vaultOnly: 'Vault only',
    names: 'File names',
    databaseNames: 'Use the names from the game database',
    databaseNamesText:
      'The launcher looks for artwork by itself, and may find more with these names. A game that you exported under another name before is there twice then, and saved games stay with the old name. Games with several files keep their names.',
    mediaSize: (kind: MediaType, files: number, size: number) =>
      kind === 'video' ? `${count(files, 'video')} · ${bytes(size)}` : bytes(size),
    gameLists: 'Game lists',
    listEntries: (games: number, place: string) => `${count(games, 'game')} → ${place}`,
    listMissing: (titles: string, games: number) =>
      `${titles} ${games === 1 ? "isn't" : "aren't"} in this export.`,
    addMissing: (games: number) => (games === 1 ? 'Export it too' : 'Export them too'),
    listLeftOut: (title: string, reason: string) => `${title} stays behind: ${reason}`,
    switchOn: (names: string, launcher: string) => `Switch ${names} on in ${launcher}`,
    switchOnText: (place: string) =>
      `This changes the launcher's settings in ${place}. Otherwise switch the lists on there.`,
    gameList: (name: string) => `Game list ${name}`,
    noListFormat: 'This format has no game lists',
    onlyGames: 'Export only the games',
    listFile: 'List file',
    listWhich: 'Which games does the list name?',
    listOnly: 'Only games already there',
    listOnlyText: 'Nothing is copied. The list names the games that an earlier export left there.',
    listAll: 'Include missing games',
    listAllText: 'This export copies the missing games too, and the list names them.',
    listShows: (games: number, launcher: string) =>
      `${launcher} will show ${count(games, 'game')} in this list.`,
    listRefused: 'This list can’t go along as it is',
    renameList: 'Rename the list',
    listMissingGames: (games: number) => `The list doesn’t name ${count(games, 'game')}:`,
    showAllMissing: (games: number) => `Show all ${number(games)}`,
    listNone: 'The list would name no game. Include the missing games, or leave the list out.',
    listNotThere: 'Not there · left out of the list',
    listBehind: (reason: string) => `Left out · ${reason}`,
    switchMissing: (place: string) =>
      `${place} isn't there yet. Start the launcher once, or switch the lists on there yourself.`,

    summary: 'Export summary',
    space: 'Space this export takes',
    noFit: 'Does not fit',
    about: (size: number) => `About ${bytes(size)}`,
    left: (free: number) => `${bytes(free)} left after export`,
    programText: 'It could undo the export. Close it, then check again.',
    otherFolder: 'Choose another folder',
    tooLarge: 'A file is too large for this drive',
    tooLargeText: (name: string) => `${name}. Leave the game out, or choose another drive.`,
    copyRunningText: 'Finish or discard it before you start this export.',
    openCopy: 'Open the copy',
    fewer: 'Choose fewer games or media',
    fewerText: 'Choose a larger destination or reduce your selection.',
    videoSaves: (size: number) => `Removing video saves ${bytes(size)}.`,
    deviceRoot: 'Where does the device see this folder?',
    deviceRootText: 'The game lists need the full path on the device.',
    forExample: (example: string, why?: string) =>
      why ? `${why} For example ${example}` : `For example ${example}`,
    use: 'Use this path',
    launchCommand: 'How is a game started?',
    launchCommandText:
      'The program and its options. {file} stands for the game, {core} for the RetroArch core of its console.',
    useCommand: 'Use this command',

    editedTitles: 'Edited titles stay in the vault',
    edits: (field: Field) => `Edits stay in the vault: ${fields[field]}`,
    example: (vault: string, destination: string) => `${vault} → ${destination || 'nothing'}`,
    conflicts: (files: number) =>
      `${count(files, 'different file', 'different files')} already there`,
    conflictsText: 'Keep the file at the destination or replace it with the vault copy.',
    conflictSizes: (vault: number, there: number) =>
      `Vault ${bytes(vault)} · Destination ${bytes(there)}`,
    keep: 'Keep',
    replace: 'Replace',
    keepAll: 'Keep all',
    replaceAll: 'Replace all',
    causes: {
      system_file: 'System file missing',
      file_format: 'File type may not open',
      playlist: 'Discs may be listed wrongly',
      arcade_set: 'Arcade set may not match',
      same_name: 'May show the picture of another game',
      excluded: 'Left out',
    } satisfies Record<ExportWarning['cause'], string>,
    affected: (titles: string, more: number) =>
      titles + (more > 0 ? ` and ${number(more)} more` : ''),
    locate: 'Locate file',
    showSystemFiles: 'Show in System files',
    continueWithout: 'Continue without this file',
    continueAnyway: 'Continue anyway',
    leaveOut: 'Leave games out',
    excludedReview: (games: number) => `${count(games, 'game')} left out · Review`,
    changes: 'What will change',
    toCopy: 'Games to copy',
    alreadyThere: 'Already there',
    excluded: 'Left out',
    systemFiles: 'System files',
    covers: 'Chosen covers',
    coverChosen: 'Chosen by you',
    coverOther: 'The main cover is missing or can’t be used',
    notKnown: 'Not known',
    andMore: (games: number) => `and ${count(games, 'more game')}`,
    includedMedia: 'Included media',
    reviewFiles: 'Review files',
    closeFirst: (product: string) => `Close ${product} before exporting.`,
    savesStay: 'Saves are untouched.',
    start: (games: number) => `Export ${count(games, 'game')}`,

    files: 'Files of this export',
    excludedGames: 'Games left out',
    staysBehind: 'Stays in the vault',
    states: {
      new: 'New',
      identical: 'Identical',
      updated: 'Updated',
      excluded: 'Left out',
      conflicting: 'Different',
    } satisfies Record<PlannedFileState, string>,
    change: (before: number, after: number) => `Before ${bytes(before)}, after ${bytes(after)}`,
    noFiles: 'No files',
    more: 'Show more',
    renamedFiles: 'File names',
    onlyMain: 'Several in the vault, only the main one shows',
    mayDiffer: 'It arrives, and may look different',
    unknownFields: 'Fields that only the old library knows',
    edited: (field: Field) => `Your edit · ${fields[field]}`,

    again: 'Export again',
  },
  saves: {
    backedUp: (destination: string) => `Saves from ${destination}`,
    copied: (saves: number) => `${count(saves, 'save')} copied into the vault`,
    none: 'No saves there.',
    noPlace:
      'The app doesn’t know where the emulators used there keep saves, so it looked for none.',
    noneNew: (saves: number) => `Nothing new. The vault has copies of all ${count(saves, 'save')}.`,
    nothingNew: 'Nothing new.',
    notInVault: (missing: number, saves: number) =>
      `${number(missing)} of ${count(saves, 'save')} there ${missing === 1 ? 'isn’t' : 'aren’t'} in the vault: ${missing === 1 ? 'it couldn’t be copied, or you removed its copy' : 'they couldn’t be copied, or you removed their copies'}. Don’t delete ${missing === 1 ? 'it' : 'them'} there.`,
    noneCopied: 'No save was copied.',
    neverWritten: 'Nothing is written to the device. Every copy stays until you remove it.',
    copy: (title: string | null, name: string) => (title ? `${title} · ${name}` : name),
    state: 'save state',
    card: 'memory card or save of no single game',
    asked: (title: string) =>
      `${title}: this copy may not be the newer one. The save changed at another place too, or it was put back, deleted or started over. Both copies stay, and Needs attention asks which is newer.`,
    renamed: (title: string, save: string) =>
      `This update renames ${title}. Its save ${save} keeps the old name, so the game won’t find it there. The vault has a copy.`,
    unreadable: (file: string) =>
      `${file} couldn’t be read or copied into the vault. The next update tries again.`,
    noRoom: (size: number) =>
      `The vault’s drive needs ${bytes(size)} more for the changed saves, so none was copied.`,
    leftOut: (folder: string) => `${folder} is left out: no source settles which saves it holds.`,
    link: (path: string) =>
      `${path} is a link to another place, so the saves behind it weren’t copied.`,
    keys: (files: string) => `Key files are never copied: ${files}`,
    more: (saves: number) => `and ${number(saves)} more`,
    statesLeft: (states: number) => `${count(states, 'save state')} left there, as you asked.`,
    states: 'Back up save states too',
    statesText: 'From the next update. Save states can take several MB each.',
    undo: 'Undo this backup',
    undone: 'The backup was taken back. Its copies are in the computer’s bin.',
    // Game details
    title: 'Saves',
    empty: 'No copies of saves yet. Updates of a remembered destination and imports bring them.',
    from: (place: string, date: string) => `From ${place} · ${date}`,
    newest: 'Newest',
    inVault: (path: string) => `In the vault: ${path}`,
    question: 'Asked in Needs attention',
    kinds: { save: 'Save', state: 'Save state' } as Record<SaveKind, string>,
    remove: (name: string) => `Remove ${name}`,
    removeText: 'Its file goes to the computer’s bin. The other copies stay.',
    removeTitle: (name: string) => `Remove this copy of ${name}?`,
    removeLast:
      'It is the only copy of this save in the vault. Its file goes to the computer’s bin, where you can still get it back.',
    removeOne:
      'Its file goes to the computer’s bin, where you can still get it back. The other copies stay.',
    removeYes: 'Remove copy',
    keep: 'Keep it',
  },
  remembered: {
    kicker: 'Remembered',
    none: 'None yet. After an export, its report offers to remember the destination. This list then shows what is waiting for it.',
    counts: ({ added, gone, changed }: { added: number; gone: number; changed: number }) =>
      [
        added ? `${number(added)} to add` : '',
        gone ? `${number(gone)} no longer chosen` : '',
        changed ? `${number(changed)} changed` : '',
      ]
        .filter(Boolean)
        .join(' · '),
    waiting: (counts: string) => `Changes waiting · ${counts}`,
    upToDate: 'Up to date',
    away: 'Not connected',
    noRecord: 'Another card at its place',
    awayWaiting: (counts: string) => `Not connected · waiting: ${counts}`,
    otherMark: 'Another mark on the card',
    otherDrive: 'Another drive at its place',
    noMark: 'Card without a mark',
    wellKicker: 'Remembered destination',
    app: 'App',
    apps: 'Apps',
    games: 'Games',
    lastUpdate: 'Last update',
    waitingName: 'Waiting',
    nothing: 'Nothing',
    /** Such as `All of Game Boy · 2 single games`. `systems` are their names, joined. */
    choice: (systems: string, singles: number) =>
      [systems ? `All of ${systems}` : '', singles ? count(singles, 'single game') : '']
        .filter(Boolean)
        .join(' · ') || 'No games',
    awayTitle: (card: string) => `${card} is not connected`,
    awayText: (name: string) =>
      `Connect it to update ${name}. What is waiting is counted from your vault.`,
    elsewhere: 'It’s on another card now',
    noRecordTitle: (card: string) => `${card} has no record of this vault`,
    noRecordText: (card: string, name: string) =>
      `It may be another card, or the card was set up again. Choose ${card} under the locations to export to it once. Its report then asks whether it is ${name}.`,
    noMarkTitle: 'This card has no mark yet',
    noMarkText: (card: string, name: string) =>
      `${card} was written by an earlier version of the app, so it can’t show that it is ${name}. Export to it once. Its report then asks whether it is ${name}.`,
    otherMarkTitle: (card: string, name: string) =>
      `${card} doesn’t carry the mark of ${name}’s last update`,
    otherMarkText:
      'Review update asks whether it is the card first. Nothing is written before that.',
    otherDriveTitle: (name: string) => `This is another drive than at ${name}’s last update`,
    nothingToWrite: 'Nothing to write',
    nothingToWriteText: (name: string) =>
      `${name} has every game of its choice. Review update still brings back favourites, plays and saves.`,
    shared: 'Each update writes every app. Files they share are written once.',
    ownGames: 'It takes its own games, not the ones ticked in the vault.',
    forget: 'Forget',
    reviewUpdate: 'Review update',
    exportOnce: 'Export once',
    otherApp: 'Export another app here',
    here: (card: string, name: string) => `${card} is remembered as ${name}`,
    hereText: (name: string) =>
      `An export of another app here can be added to ${name} in its report. To update ${name}, choose it above.`,
    blankText: (card: string, name: string) =>
      `${card} has no record of ${name}, so this export goes there once. Its report then asks whether it is ${name}.`,
    hasApp: (name: string, app: string) =>
      `${name} has ${app} already. Choose ${name} above to update it.`,

    forgetTitle: (name: string) => `Forget ${name}?`,
    forgetText: (name: string) =>
      `The app stops remembering ${name}: its name, its choice of games and what came back from it.`,
    nothingChanges: (card: string) => `Nothing on ${card} changes`,
    staysText: 'Games, pictures, game lists, saves and settings stay as they are.',
    forgetLater: (card: string) =>
      `Favourites and plays made there since the last update won’t come back. You can still export to ${card}, and remember it again in that export’s report.`,
    forgetYes: (name: string) => `Forget ${name}`,
    forgotten: (name: string, card: string) => `${name} forgotten. Nothing on ${card} changed.`,

    cardTitle: (name: string) => `Is this the card of ${name}?`,
    cardText: (card: string, name: string, last: string) =>
      `${card} is connected, but it doesn’t carry the mark of ${name}’s last update (${last}). Nothing was read or written.`,
    whyTitle: 'This happens when',
    whyOlder: (name: string) =>
      `this card is a copy of ${name} made before its last update, or it was put back from a backup of the card. Its mark is older.`,
    whyNewer: (name: string) =>
      `${name} was updated later from another copy of this vault, or this vault was put back from a backup. The card’s mark is newer than the vault knows.`,
    isCard: 'This is the card',
    isCardText: (name: string, card: string) =>
      `Update ${name} here from now on. The review compares with what is really on ${card}.`,
    notNow: 'Not now',
    notNowText: 'Nothing changes. Connect the card you updated last, if it isn’t this one.',
    /** `place`: where the destination was, or `null` for another drive at the same place. */
    twinText: (card: string, name: string, place: string | null) =>
      place
        ? `${card} carries the mark of ${name}, but ${name} was at ${place} before. Nothing was written.`
        : `${card} carries the mark of ${name}, but it is another drive than at the last update. Nothing was written.`,
    twinCopy: 'this is a copy of everything on it, such as one made to have two.',
    twinSame: 'it is the same card, last used at another computer or in another reader.',
    isCopy: 'It’s a copy',
    isCopyText: (name: string) =>
      `Export to it once. ${name} stays where it is, and the report offers to remember this card too.`,
    twinNotNow: 'Nothing changes.',
    whereTitle: (name: string) => `Where is ${name} now?`,
    whereText: (name: string) =>
      `Choose the card or folder that holds ${name} now, for example after you copied it to a new card or set the card up again.`,
    onlyFree: 'Places that are remembered already are not listed.',
    whatChanges: 'What changes',
    whatChangesText: (name: string, place: string) =>
      `${name} is updated at ${place} from now on. Its games and what came back stay. The next update compares with what is there and copies what is missing. Nothing is written before that update.`,
    fromNow: (name: string, card: string) => `From now on ${name} is updated on ${card}.`,
    movedTo: (name: string, place: string) => `${name} is now at ${place}.`,
    stayed: (folders: string) => `These folders stayed where they were, so check them: ${folders}`,

    bringing: (name: string) => `Bringing back changes from ${name}`,
    stop: 'Stop',
    inVault: 'Already in your vault. Your edits stayed.',
    undo: 'Undo',
    undone: 'What came back was undone. It isn’t offered again.',
    goneTitle: (games: number) => `No longer chosen · ${number(games)}`,
    goneText: (card: string) => `Their files stay on ${card} unless you tick a game.`,
    remove: (title: string, card: string) => `Remove ${title} from ${card}`,
    oldPlace: 'Files at an old place',
    files: (files: number) => count(files, 'file'),
    changedStay: (files: number) => `${count(files, 'file')} you changed there stay`,
    alwaysStay: 'Files you changed there, saves, settings and other people’s files always stay.',
    shares: (apps: string) => `Each update writes ${apps}. Files they share are written once.`,
    update: (name: string) => `Update ${name}`,
    toAdd: 'To add',
    changed: 'Changed',
    noLonger: 'No longer chosen',

    rememberTitle: 'Remember this destination',
    rememberText:
      'Next time, step 1 of Export shows what is waiting for it, and one review updates it. Nothing is written before that review.',
    name: 'Name of this destination',
    nextTime: 'Games next time',
    followNew: 'New games of a whole console go along. Single games stay as they are.',
    remember: 'Remember',
    rememberedAs: (name: string) => `Remembered as ${name}`,
    showsWaiting: 'Step 1 of Export shows what waits for it.',
    showInExport: 'Show in Export',
    addApp: (app: string) => `Add ${app}`,
    addAppText: (app: string, apps: string) =>
      `Add ${app} to it, so that each update writes ${apps} and ${app} together.`,
    appAdded: (app: string, name: string) => `${app} was added to ${name}.`,
    upToDateNow: (name: string) => `${name} is up to date`,
    notAllThere: (name: string) => `Not every file reached ${name}`,
    notAllThereText: 'The files that failed are named in this report.',
    waitsNow: (name: string, counts: string) => `Waiting for ${name} · ${counts}`,
    noMarkReportText: (card: string, name: string) =>
      `${card} now carries the mark of this export. Say that it is ${name}, so that it can be updated from now on.`,
  },
  activity: {
    title: 'Activity',
    intro: 'Continue a copy or open an earlier report.',
    inProgress: 'In progress',
    reports: 'Reports',
    empty: 'No imports or exports yet.',
    summary: ({ kind, state, games, doneBytes, totalBytes, stopped }: Operation) => {
      const [name, doing, done] =
        kind === 'export'
          ? ['Export', 'Exporting', 'exported']
          : ['Import', 'Importing', 'imported']
      const why = stopped
        ? ` · ${text.operation.stopped[stopped.reason](stopped.detail).short}`
        : ''
      const copied = `${totalBytes ? Math.floor((doneBytes / totalBytes) * 100) : 0}% copied`
      return {
        running: `${doing} ${count(games, 'game')} · ${copied}`,
        interrupted: `${name} stopped · ${copied}${why} · Continue or discard`,
        partial: `${name} partly finished · ${count(games, 'game')}`,
        done: `${count(games, 'game')} ${done} and checked`,
        discarded: `${name} discarded · ${count(games, 'game')}`,
      }[state]
    },
  },
  settings: {
    title: 'Settings',
    openOther: 'Open another vault',
    pages: 'Settings pages',
    page: 'Page',
    groups: { library: 'Library', application: 'Application' },
    available: (free: number) => `${bytes(free)} available`,
    backToTask: 'Back to Find artwork',
    vault: 'Vault',
    used: 'used by this vault',
    free: 'free',
    measuring: 'Measuring the vault…',
    notMeasured: 'The space can’t be read now',
    games: 'Games',
    media: 'Media',
    other: 'Other',
    showFolder: 'Show folder',
    backups: 'Backups',
    catalogBackups: 'Catalog backups',
    lastBackup: (date: string | null) => (date ? `Last backup · ${date}` : 'None yet'),
    viewBackups: 'View backups',
    chooseBackup:
      'Titles, edits and links go back to the backup you choose. You see what is lost before anything changes.',
    move: 'Move or back up the vault',
    moveText: 'Games, media, BIOS files and catalog',
    viewSteps: 'View steps',
    moveSteps: (path: string) => [
      'Close Retro Vault Sync.',
      `Copy the entire folder ${path} including library.sqlite, media and original files.`,
      'Open the copied folder and check its files before you stop using the old drive.',
    ],
    appearance: 'Appearance',
    theme: 'Theme',
    themes: { system: 'System', light: 'Light', dark: 'Dark' },
    themeText: {
      system: 'Follows your computer’s appearance.',
      light: 'Stays light, whatever the computer uses.',
      dark: 'Stays dark, whatever the computer uses.',
    },
    maintenance: 'Maintenance',
    localFiles: 'Local files',
    maintenanceText: 'Original games, media and personal edits stay in the vault.',
    rebuild: 'Search index & thumbnails',
    rebuildText: 'Recreate from the vault.',
    rebuildOpen: 'Rebuild…',
    rebuildTitle: 'Rebuild search and thumbnails?',
    rebuildExplain:
      'Search and thumbnails will be recreated. No files or personal edits will change.',
    rebuildStart: 'Rebuild',
    rebuilding: 'Rebuilding search and thumbnails',
    rebuilt: 'Search and thumbnails rebuilt',
    json: 'Game details',
    jsonText: 'Export the catalog as JSON. This is no backup.',
    jsonOpen: 'Export JSON…',
    jsonTitle: 'Save game details as JSON',
    jsonExplain:
      'Share a copy of game details without ROMs, media or system files. The app can’t restore a vault from it.',
    jsonSave: 'Save file',
    jsonSaved: 'Game details saved',
    about: 'About & logs',
    backupsText:
      'Catalog backups protect your edits. Copy the entire vault folder to protect your files too.',
    application: 'Application',
    version: 'Version',
    versionText: 'Checks GitHub only when requested.',
    logsText: 'Stored on this computer.',
    creditsTitle: 'Credits & licences',
    creditsText: 'App, libraries and data sources',
    viewCredits: 'View credits',

    licence: 'Licence: GPL-3.0-only',
    credits: { app: 'This app', data: 'Reference data', library: 'Libraries' },
    logs: 'Logs',
    showLogs: 'Show logs',
    check: 'Check for updates',
    checking: 'Checking…',
    newVersion: (version: string) => `Version ${version} is out`,
    newVersionText:
      'Its page has the installers and what changed. The app doesn’t download or install anything by itself.',
    openRelease: 'Open its page',
    upToDate: 'This is the newest version',
    noRelease: 'No version has been published yet',
    offline: 'GitHub can’t be reached',
    offlineText: 'Check the internet connection and try again.',
  },

  arcade: {
    title: 'Arcade list',
    none: 'No arcade list chosen',
    text: 'Arcade sets are compared with a DAT file for the version of your emulator. This app can’t ship one, so choose your own. The vault remembers it.',
    unreadable: 'The arcade list can’t be read',
    unreadableText:
      'Arcade games are not compared with it. Connect its drive or choose the file again.',
    choose: 'Choose arcade list',
    other: 'Choose another list',
    remove: 'Go on without a list',
  },

  gameDatabase: {
    title: 'Game database',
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
    remove: 'Remove',
    addFile: 'Add a list file',
    addFileTitle: 'Add a list file to recognise games',
    reading: (name: string) => `Reading ${name}`,
    readingProgress: (done: number, total: number) => `${number(done)} of ${number(total)} files`,
    brings: (games: number, consoles: number) =>
      `${count(games, 'game')} for ${count(consoles, 'system')}`,
    lists: (lists: number, games: number) => `${count(lists, 'list')} · ${count(games, 'game')}`,
    systemOf: (name: string) => `System of ${name}`,
    unknown: 'Which system is this?',
    chooseSystem: 'Choose a system',
    leaveOut: 'Leave it out',
    suggested: 'Suggested',
    allSystems: 'All systems',
    support: (sets: number) => `details of ${count(sets, 'set')}`,
    skipped: (files: number) => `${count(files, 'file')} skipped`,
    more: (files: number) => `and ${number(files)} more`,
    add: 'Add',
    adding: (name: string) => `Adding ${name}…`,
    nothing: 'Choose a system for at least one list.',
    fill: 'Fill in empty details',
    fillShort: 'Keep existing values and personal edits.',
    fillGaps: 'Fill gaps',
    betterShort: 'Review suggestions before changing anything.',
    compare: 'Compare',
    details: 'Game details',
    whichFields: 'Which fields can change?',
    whatFor: 'What do databases do?',
    priority: 'Match priority',
    priorityText: 'When two are equally good, the higher one wins.',
    kinds: { project: 'Download', download: 'Download', file: 'Local file' },
    versionOf: (version: string) => `Version ${version}`,
    offer: (source: string) =>
      `From ${source}. Downloading asks for that one file. Nothing about your games is sent.`,
    looking: 'Looking for the download…',
    downloadSize: (size: string) => `Download · ${size}`,
    fillText:
      'Genre, year, players, developer, publisher, series and version of every game, where a database knows them, and the title of arcade games that have none. Details from your libraries, your edits and details you cleared stay as they are.',
    filling: 'Filling in details…',
    filled: (details: number, games: number, titles: number) =>
      [
        details && `Filled in ${count(details, 'detail')} of ${count(games, 'game')}.`,
        titles && `${count(titles, 'other title')} for arcade games in Needs attention.`,
      ]
        .filter(Boolean)
        .join(' ') || 'No database knows more about the games.',
    unfilled: 'The filled-in details were taken out again.',
    fillNow: 'Fill in details',
    better: 'Find better details',
    betterText:
      'Compares what your libraries say with the databases, and lists every better value in Needs attention. Nothing changes until you accept it there.',
    finding: 'Comparing details…',
    found: (details: number, games: number) =>
      details
        ? `${count(details, 'better detail')} of ${count(games, 'game')} in Needs attention.`
        : 'The databases know nothing better.',
    knows: (name: string, games: number) =>
      games ? `${name} knows ${number(games)} of your games` : `${name} knows none of your games`,
    knowsText: (content: number, name: number, details: number, games: number) =>
      [
        content && name
          ? `${number(content)} by their content and ${number(name)} by their file name only.`
          : content
            ? 'All of them by their content.'
            : name
              ? 'All of them by their file name only.'
              : '',
        details
          ? `It can fill in ${count(details, 'empty detail')} of ${count(games, 'game')}.`
          : 'It has nothing for their empty details.',
      ]
        .filter(Boolean)
        .join(' '),
    /** What a database is good for, by its details. */
    gives: (games: boolean, ...given: Field[]) => {
      const words: Partial<Record<Field, string>> = {
        release_date: 'years',
        developer: 'makers',
        publisher: 'makers',
        players: 'players',
        genre: 'genres',
        series: 'series',
        title: 'titles',
        revision: 'versions',
      }
      const details = given.flatMap((field) => words[field] ?? [])
      return `Gives ${list([...new Set([...(games ? ['names', 'checksums'] : []), ...details])])}`
    },
    readAgainTitle: (...names: string[]) => `Read ${list(names)} once more`,
    readAgainText:
      'An earlier version of the app kept only the names of these arcade sets. Once read again, the content of your arcade games is compared with them. Until then, games are known by their file names. For a list that came from a file, choose that file again.',
    readAgain: (size: string | null) => (size ? `Read again · ${size}` : 'Read again'),
    readAgainLabel: (name: string, size: string | null) =>
      size ? `Read ${name} again · ${size}` : `Read ${name} again`,
    downloadTitle: (name: string) => `Download ${name}?`,
    downloadMore: 'Download…',
    downloadingSource: (name: string) => `Downloading ${name}`,
    licence: 'Licence',
    from: 'From',
    onlyApp: 'The request names only the app and its version. Nothing about your games is sent.',
    loadingSources: 'Looking for databases…',
    forVault:
      'Only lists for the systems in this vault are downloaded. You see what a database brings before anything is added.',
    noDownloads: 'No database that the app may download has lists for the systems in this vault.',
    fromSite: 'From its own site',
    refusesApps:
      'These sites don’t let apps download. Download the file in your browser, then choose it here.',
    openShort: 'Open its page',
    openPage: (site: string) => `Open ${site} in the browser`,
    opened: 'Opened in your browser.',
    chooseDownloaded: 'Choose the downloaded file',
    // Settings: every database, its order and updates (J25.5)
    titles: 'Game databases',
    noneText:
      'They recognise your games by their checksums. Without one, games are recognised by their file names only. The app works without them.',
    listText:
      'They recognise your games by their checksums and fill in empty details. They are kept in this vault, so they move with it.',
    none: 'No game database',
    addDatabase: 'Add database',
    addTitle: 'Add a game database',
    projectRow: 'Retro Vault Sync game database',
    allInUse: 'Every database the app may download is in use.',
    fromComputer: 'From this computer',
    chooseFile: 'Choose a file',
    chooseFileText: 'A list, or a zip of many lists, that you downloaded yourself',
    listLabel: 'Game databases, first wins',
    order:
      'When databases give different details, the best one for each detail fills it in: one that two of them share, or the one that knows it best. Between two that are equally good, the higher one wins. Your edits and imported details always stay.',
    checkText:
      'Only Check for updates asks the sites, and only for the date of each list. The request names only the app and its version. Credits are in About & logs.',
    checkNow: 'Check for updates',
    checkAgain: 'Check again',
    checking: 'Checking…',
    checkedAt: (time: string) => `Checked at ${time}`,
    offline: 'No connection',
    offlineText: 'Newer versions can’t be checked now. Your databases keep working.',
    someOffline: (...names: string[]) => `${list(names)} can’t be reached`,
    someOfflineText: 'The other answers stand. Your databases keep working.',
    waiting: (...vaults: string[]) => `Waiting for ${list(vaults)}`,
    stopWaiting: (vault: string) => `Don’t wait for ${vault}`,
    waitingText:
      'Game databases that you added in an earlier version stay in the app’s folder until each vault you opened here has its own copy. Open each one once.',
    updates: (databases: number) => `${count(databases, 'database')} can be updated`,
    updatesText: 'Only their dates were asked for. Nothing was downloaded.',
    upToDate: 'Up to date',
    unchecked: 'Not checked',
    moveUp: (name: string) => `Move ${name} up`,
    moveDown: (name: string) => `Move ${name} down`,
    moved: (name: string, place: number, total: number) =>
      `${name} moved to place ${place} of ${total}.`,
    content: (consoles: number, games: number) =>
      consoles || games
        ? `${count(consoles, 'console')} · ${count(games, 'game')}`
        : 'Details of arcade sets',
    licenceOf: (licence: string | null) => `Licence: ${licence ?? 'not stated in the file'}`,
    fromProject: 'Downloaded from Retro Vault Sync releases',
    fromSource: (name: string) => `Downloaded by the app from the site of ${name}`,
    fromFile: 'Added by you from a file',
    update: (size: string | null) => (size ? `Update · ${size}` : 'Update'),
    updateLabel: (name: string, size: string | null) =>
      size ? `Update ${name} · ${size}` : `Update ${name}`,
    chooseNewer: 'Choose a newer file',
    chooseNewerLabel: (name: string) => `Choose a newer file for ${name}`,
    removeLabel: (name: string) => `Remove ${name}`,
    removeOne: (name: string) => `Remove ${name}?`,
    removeOneText:
      'Games keep their titles, matches and details. Later imports are not matched against it.',
    removed: (name: string) => `${name} removed`,
    removedText: 'Games keep their titles, matches and details.',
    added: (name: string) => `${name} added`,
    updated: (name: string) => `${name} updated`,
    noChange: 'No game in your vault gets a different match.',
    replaceTitle: 'Use this newer file?',
    replace: 'Use this file',
    changesTitle: (games: number) => `${count(games, 'game')} would get a different match`,
    changesText: (name: string | null) =>
      `${name ?? 'A changed database'} recognises these games in your vault differently. Nothing changes before you choose.`,
    now: (entry: string) => `Now: ${entry}`,
    unmatched: (file: string) => `Now: unmatched · ${file}`,
    after: (entry: string, title: string | null, edited: boolean) =>
      `After: ${entry}${edited ? ' · your title stays' : title ? ` · title becomes ${title}` : ''}`,
    changeTick: (title: string, entry: string) => `${title}: change the match to ${entry}`,
    changesNote: 'Titles you edited stay yours. A game you leave unticked keeps its present match.',
    chosen: 'You chose this match',
    keepAll: 'Keep all as they are',
    change: (matches: number) =>
      matches ? `Change ${count(matches, 'match', 'matches')}` : 'Change matches',
    changed: (matches: number) => `${count(matches, 'match', 'matches')} changed`,
    changedText: 'Titles you edited stayed as they were.',
    kept: 'Matches kept',
    keptText:
      'Your games keep their present match. The new version is used for games you import later.',
    undone: 'Matches are back as they were',
    pending: (games: number) => `${count(games, 'game')} would get a different match`,
    review: 'Review',
    inUse: 'Game databases in use',
    noneInUse: 'None. A database added in Settings is listed here with its version and licence.',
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
