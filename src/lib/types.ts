// Everything that crosses the border between the window and the engine.
//
// Rust sends these shapes with `#[serde(rename_all = "camelCase")]`. Enum texts are the engine's
// own names (`Field`, `MediaType`, `product`, target ids). Sizes are bytes, times are UTC text such
// as `2026-12-30T01:02:03Z`, and system ids are those of `data/systems.tsv`.

// ---------------------------------------------------------------- Errors and progress

/** Every command rejects with this. `kind` follows `engine::Error`. */
export interface ApiError {
  kind:
    | 'io'
    | 'disk_full'
    | 'catalog'
    | 'cancelled'
    | 'drive_offline'
    | 'destination_offline'
    | 'vault_missing'
    | 'catalog_damaged'
    | 'newer_vault'
    | 'already_open'
    /** The engine understood and declined, for example a wrong picture. The message says why. */
    | 'refused'
    | 'invalid'
    /** A site online asked to wait. The message says until when. */
    | 'wait'
    /** A request online would have sent a path. The message says which game. */
    | 'private'
    /** A site's answer about one game can't be used. The message says why. */
    | 'unusable'
    /** The three problems a source can have (see `scanSource`). */
    | 'source_empty'
    | 'source_unreadable'
    | 'source_in_vault'
    /** A folder that the source's settings name isn't here. `folder` has the question. */
    | 'source_folder_missing'
    /** An update or its resume found a card whose mark differs from that of the destination's
     *  last export. `card` has the question. */
    | 'other_card'
    /** The chosen launcher is no longer in the source. The message names it. */
    | 'source_changed'
  message: string
  folder?: FolderQuestion
  card?: CardQuestion
  /** With a problem of a source: the other launchers in its folder, to read instead. */
  others?: OtherLibrary[]
}

/** The answer "This is the card" is `moveDestinationHere(destinationId, path)`. */
export interface CardQuestion {
  destinationId: number
  path: string
}

/** A launcher that was recognised beside the one that is read or proposed. */
export interface OtherLibrary {
  product: string
  name: string
  root: string
  /** The name of its folder, when it is in another one. */
  place: string | null
  /** False when the app only recognises it. */
  canRead: boolean
}

export interface FolderQuestion {
  /** Artwork can be left out with an empty path as the answer. */
  holds: 'games' | 'artwork'
  /** The folder as the settings name it. */
  configured: string
  /** A folder that is probably meant. */
  suggestion: string | null
  /** Where the configured folder really is, when it is here behind a link. */
  linkTo: string | null
  /** How many games are there, when they can be left out like artwork. `null`: they are needed. */
  games: number | null
}

/** One of them runs at a time. Only the download goes on beside the others. */
export type TaskName = 'scan' | 'check' | 'rebuild' | 'database' | 'database-file' | 'update'

/** Progress of work the person waits for on one screen. Copying has `Operation` instead. */
export interface TaskProgress {
  task: TaskName
  done: number
  /** 0 while the total isn't known yet. */
  total: number
  current: string
  /** Only for `scan`: what was found so far, and the system being read. */
  systems: number
  games: number
  system?: string | null
}

// ---------------------------------------------------------------- Vault

export interface AppInfo {
  version: string
  os: 'windows' | 'macos' | 'linux'
}

export interface NewVersion {
  /** `null` while no version is published. */
  latest: string | null
  newer: boolean
}

export interface Vault {
  id: string
  /** Name of the vault's folder. */
  name: string
  path: string
  volume: string
}

/** What the app shows first. Every state except `open` has its own screen. */
export type VaultState =
  | { state: 'none' }
  | { state: 'open'; vault: Vault }
  | { state: 'drive_offline'; name: string; path: string; volume: string }
  | { state: 'folder_moved'; name: string; path: string }
  /** No backups means that only a full copy of the vault can help. */
  | { state: 'catalog_damaged'; name: string; path: string; backups: Backup[] }
  | { state: 'newer_vault'; name: string; path: string; schema: number }
  | { state: 'already_open'; name: string; path: string }

export interface Backup {
  id: string
  madeAt: string
  games: number
  /** What came after this backup. `null` when the catalog can't be read. */
  later: Later | null
  /** The catalog that a restore put aside. Restoring it undoes that. */
  beforeRestore: boolean
}

export interface Later {
  /** The person's edits, tags and answers. */
  changes: number
  games: number
  /** Videos and manuals too. */
  pictures: number
  systemFiles: number
}

export interface VaultStorage {
  games: number
  /** Everything in the vault's folder. */
  bytes: number
  /** The parts of `bytes` that are game files and media. */
  gameBytes: number
  mediaBytes: number
  freeBytes: number
  backups: Backup[]
}

// ---------------------------------------------------------------- Library

/** Text names of `formats::model::Field`. */
export type Field =
  | 'title'
  | 'sort_title'
  | 'alt_titles'
  | 'description'
  | 'developer'
  | 'publisher'
  | 'genre'
  | 'series'
  | 'players'
  | 'release_date'
  | 'rating'
  | 'age_rating'
  | 'region'
  | 'language'
  | 'revision'
  | 'favorite'
  | 'hidden'
  | 'completed'
  | 'kid_game'
  | 'broken'
  | 'play_count'
  | 'play_time'
  | 'last_played'
  | 'emulator'
  | 'core'

/** Text names of `formats::model::MediaType`. */
export type MediaType =
  | 'cover'
  | 'back_cover'
  | 'box_3d'
  | 'physical_media'
  | 'screenshot'
  | 'title_screen'
  | 'logo'
  | 'marquee'
  | 'fanart'
  | 'mix'
  | 'bezel'
  | 'map'
  | 'video'
  | 'manual'
  | 'other'

/** `verified` is the catalog's `available`: the file passed its last check. */
export type FileStatus = 'verified' | 'missing' | 'changed' | 'unknown'

export interface System {
  id: string
  name: string
}

export interface SystemCount extends System {
  games: number
  bytes: number
}

export interface Tag {
  id: number
  name: string
  games: number
}

/** A named list of games for a launcher's collection. A tag describes games, a list names them. */
export interface GameList {
  id: number
  name: string
  /** `null` for a list by hand. */
  rule: ListRule | null
  /** Games of a list by hand. A list by rule is counted when it is opened. */
  games: number | null
  /** This version of the app can't read its rule. */
  broken: boolean
}

/** The search and filters of a list by rule. Its games are in title order. */
export interface ListRule {
  text: string
  system: string | null
  region: string | null
  status: FileStatus | null
  favorites: boolean
  /** By name. */
  tag: string | null
  missingMedia: MediaType | null
  edited: boolean
}

/** A collection that an imported source had, offered as a list. */
export interface ListOffer {
  sourceId: number
  /** Such as `OLD CARD · ES-DE`. */
  source: string
  name: string
  /** Its games in the vault, in its order. */
  games: GameRef[]
  /** Entries that lead to no game of the vault. */
  unresolved: string[]
}

/** What the rail, the footer and the filters need. */
export interface LibrarySummary {
  games: number
  bytes: number
  verified: number
  favorites: number
  /** Problems only. Questions aren't counted. */
  problems: number
  /** Systems with games, by name. */
  systems: SystemCount[]
  tags: Tag[]
  /** By name. */
  gameLists: GameList[]
  /** Regions that occur, by name. */
  regions: string[]
  /** A game database is installed. Without one, names come from the files. */
  gameDatabase: boolean
  /** The last change to several games, while it can be undone. */
  lastChange: Change | null
}

export interface Change {
  action: 'favorite' | 'tags' | 'system' | 'details' | 'choices'
  games: number
}

/** The better details that wait in Needs attention. */
export interface BetterDetails {
  games: number
  details: number
}

/** What one run of Fill in details filled. */
export interface FilledDetails {
  games: number
  details: number
  /** Titles of arcade lists that now wait in Needs attention, because the games have others. */
  titles: number
  /** What `undoFill` takes back, `null` when the run filled nothing. */
  change: number | null
}

export type SortKey = 'title' | 'system' | 'region' | 'bytes' | 'status'

/** All conditions apply together. `null`, `false` and an empty text mean any. */
export interface GameQuery {
  text: string
  system: string | null
  tag: number | null
  favorites: boolean
  region: string | null
  status: FileStatus | null
  missingMedia: MediaType | null
  edited: boolean
  /** Games added by one import. */
  importId: number | null
  sort: SortKey
  descending: boolean
}

export interface GamePage {
  /** All games that match, not only these rows. */
  total: number
  bytes: number
  rows: GameRow[]
}

export interface GameRow {
  id: number
  title: string
  /** Such as `World, set 1` or `Rev 1`. */
  version: string | null
  /** Only where another game of the console has the same title and version, or both have none. */
  fileName: string | null
  system: string
  favorite: boolean
  /** The person changed at least one detail. */
  edited: boolean
  /** Text of the source, or `null`. */
  genre: string | null
  tags: string[]
  region: string | null
  bytes: number
  status: FileStatus
  /** The missing disc of a game that has others. */
  missingDisc: number | null
  /** Kinds of media the game has. */
  media: MediaType[]
  arcadeSet: ArcadeSet | null
}

/** How a list knows an arcade game: the content of its archive is a set of the list, only its
 *  file name is, or no list has it. `null` for other games and while no list was asked. */
export type ArcadeSet = 'content' | 'name' | 'none'

export interface GameDetails {
  id: number
  title: string
  system: string
  favorite: boolean
  edited: boolean
  region: string | null
  bytes: number
  status: FileStatus
  missingDisc: number | null
  tags: Tag[]
  /** What to do about the status, or `null` when nothing is wrong. */
  issue: GameIssue | null
  /** `null` when no list knows this game, or none is installed. */
  recognised: Recognised | null
  arcadeSet: ArcadeSet | null
  /** Every field with a value, plus genre, release_date, players, developer and publisher. */
  fields: FieldValue[]
  /** Fields of the source without a place of their own. */
  otherFields: SourceField[]
  media: MediaFile[]
  files: GameFile[]
  systemFiles: SystemFileRow[]
  /** Copies of its saves from devices and sources, the latest backup first. */
  saves: SaveCopy[]
}

/** The entry of a game database or arcade list that a game was recognised as. */
export interface Recognised {
  /** `no-intro`, `redump`, `mame` or `arcade`. */
  database: string
  list: string
  version: string
  /** What was compared; `answer` is a match by name that the person accepted. */
  by: 'sha1' | 'md5' | 'crc32' | 'serial' | 'name' | 'answer'
  /** The content is exactly that of the entry. Only then it is a known good copy. */
  verified: boolean
  /** What the entry says otherwise than the game. */
  differs: KnownValue[]
  /** For an arcade game known by its name only. `null` when no list can tell. */
  lacks: Lacks | null
}

/** What an archive lacks of its arcade set, by the file names in the list. */
export interface Lacks {
  missing: string[]
  /** There, with other content. */
  other: string[]
  /** The parent set, such as `sf2`, that has the other missing files. */
  parent: string | null
}

export interface KnownValue {
  field: 'title' | 'region' | 'revision'
  value: string
}

export type GameIssue =
  | { fix: 'locate'; target: LocateTarget }
  | { fix: 'compare'; problemId: string }
  | { fix: 'review'; questionId: number }

export interface FieldValue {
  field: Field
  /** The shown value. `null` when unknown or cleared. */
  value: string | null
  /** What the source said. */
  original: string | null
  edited: boolean
  /** Library the original came from. */
  source: string | null
  /** The game database whose value the person took instead of the original. */
  takenFrom?: string
  /** The game database that filled in the original, or the site that gave it to a scraper's
   *  cache, and when. */
  provided?: Provided
}

export interface Provided {
  by: string
  /** UTC, such as `2026-01-01T00:00:00Z`. */
  at?: string
  /** The site's own id of the game or picture, for a value fetched online. */
  id?: string
  /** The site's licence note, for a value fetched online. */
  licence?: string
}

export interface SourceField {
  name: string
  value: string
  source: string
}

/** One save from Edit details. Everything is applied or nothing. */
export interface DetailChanges {
  /** `null` clears a field on purpose. */
  set: Partial<Record<Field, string | null>>
  /** Fields that go back to the source's value. */
  revert: Field[]
}

export interface GameFile {
  /** `null` for a part that was never found. */
  id: number | null
  name: string
  /** Relative to the vault. */
  path: string
  role: string
  disc: number | null
  bytes: number
  status: FileStatus
  checkedAt: string | null
  source: string | null
}

export interface MediaFile {
  id: number
  fileId: number
  kind: MediaType
  name: string
  bytes: number
  /** The one that lists and exports use for its kind. */
  main: boolean
  status: FileStatus
  region: string | null
  language: string | null
  disc: number | null
  source: string | null
}

/** A kind of picture or a detail whose alternatives are shown. */
export type AlternativeKind = { of: 'media'; name: MediaType } | { of: 'detail'; name: Field }

/** Which picture, by its media id, or which value of a detail. */
export type Pick = { media: number } | { value: string }

/** One picture of a kind or one value of a detail, beside the others (J22.8). */
export interface Alternative {
  pick: Pick
  /** The detail's text, or the file name of a picture. */
  value: string
  /** For a picture, its file for `pictureUrl`. */
  fileId: number | null
  /** The one the game uses. */
  current: boolean
  /** The person chose it: a main picture they picked, or their own value of a detail. */
  chosen: boolean
  /** The library it came from. `null` for the person's own value or a database's. */
  source: string | null
  /** The site that gave it to the library and when, or the game database that gave it. */
  provided: Provided | null
  region: string | null
  /** Width and height of a picture. */
  size: [number, number] | null
  /** Skyscraper may have made the picture smaller. */
  madeSmaller: boolean
}

/** A game's alternatives after a choice or a removal, and the change for `undoAlternative`.
 *  `null` when nothing changed. */
export interface Chosen {
  alternatives: Alternative[]
  change: number | null
}

/** What a choice for ticked games is made by. */
export type Among = { source: number } | { region: string }

export interface ChoiceOption {
  among: Among
  name: string
}

export interface ChoiceGame {
  id: number
  title: string
}

/** What a choice for ticked games would do. */
export interface ChoiceCounts {
  /** The games that use another one. */
  changes: ChoiceGame[]
  /** Games that use it already. */
  already: number
  /** Games where the person chose one themselves. They stay as they are. */
  own: number
  /** Games that have none from it. */
  none: number
}

export interface RemovalPreview {
  games: number
  /** Files only these games or questions use. They go to the computer's bin. */
  files: number
  bytes: number
  /** Files other games use too. They stay. */
  sharedFiles: number
}

// ---------------------------------------------------------------- System files

export type SystemFileGroup = 'bios' | 'firmware' | 'support' | 'settings'

export type SystemFileCondition =
  'verified' | 'missing' | 'changed' | 'optional' | 'unknown' | 'installation_needed'

/** One file, or one expected file that isn't there. */
export interface SystemFileRow {
  id: string
  group: SystemFileGroup
  name: string
  /** The systems it serves, the likeliest first. */
  systems: string[]
  /** Such as `Beetle PSX · Europe`. */
  usedBy: string
  condition: SystemFileCondition
  /** Games that depend on it. */
  games: number
}

export interface SystemFileDetails extends SystemFileRow {
  /** `null` while missing. */
  path: string | null
  bytes: number | null
  /** What needs this file. One file can meet several. */
  uses: Requirement[]
  /** The first of the affected games. `games` has the full number. */
  examples: GameRef[]
  /** For settings: names of files that weren't imported, because they can hold a login. */
  leftOut: string[]
}

export interface Requirement {
  system: string
  emulator: string | null
  region: string | null
  /** The files that meet it. One is enough. */
  names: string[]
  /** `null` when nothing says whether it is needed. */
  required: boolean | null
  /** What happens without it. */
  consequence: string
}

export interface GameRef {
  id: number
  title: string
  system: string
}

// ---------------------------------------------------------------- Locate a file

export type LocateTarget =
  { kind: 'game_file'; gameId: number; name: string } | { kind: 'system_file'; id: string }

/** The answer about a file the person points to. Nothing has been copied yet. */
export interface LocateMatch {
  target: LocateTarget
  /** Name of what was missing. */
  expected: string
  path: string
  bytes: number
  /** `exact` by content, `likely` by size and file type, `different` can't be used. */
  match: 'exact' | 'likely' | 'different'
  reason: string
  /** Games that this file completes. */
  games: number
}

// ---------------------------------------------------------------- Import

/** The person's own list of arcade sets, a DAT file. The vault remembers it. */
export interface ArcadeList {
  path: string | null
  /** False when the file is gone or no longer such a list. */
  readable: boolean
}

export interface ScanRequest {
  /** Folder, card or single file. */
  path: string
  /** Separate folder with artwork. */
  mediaPath: string | null
  /** Answers to `source_folder_missing`: where each configured folder is. */
  folders?: Record<string, string>
  /** The launcher that the person chose, where the folder holds several. */
  library?: { product: string; root: string }
}

/** What the person decided in the import wizard. `scanSource` answers with the usual ones. */
export interface ImportChoices {
  groups: ImportGroupChoice[]
  includeVideos: boolean
  /** Folder for a new vault. `null` uses the open one. */
  newVaultPath: string | null
  route: ImportRoute
  /** Only a part: the chosen games, by `ImportGame.id`. `null` takes every game of the included
   *  groups, also those in `leftOut` (D-48), as `engine::import::Choices::picked`. */
  picked: string[] | null
  /** Games that the last import of the source left out. Only a part starts with them unticked,
   *  Everything takes them. */
  leftOut: string[]
  /** For media and details of games that are in the vault, on every route. */
  rule: ImportRule
  /** Only with the rule `per_kind`. A kind left out fills gaps. `skip` also leaves it out for
   *  new games. */
  kinds: Partial<Record<ImportKind, KindRule>>
  /** Matches the person accepted: `ImportGame.id` to the game of the vault. Such a game
   *  isn't added and brings only media and details. Asked again at the next import (D-40). */
  matched: Record<string, number>
  /** Games answered with "Not the same": `ImportGame.id` to the game of the vault. Remembered
   *  for those two files at Start import. */
  notSame: Record<string, number>
  /** Answers of Compare, for kinds with the rule `ask`. */
  answers: ImportAnswer[]
  /** The same answer for every other open question of a kind. Never for an own edit. */
  rest: Partial<Record<ImportKind, CompareAnswer>>
  /** Only media and details for one system or for some games of the vault. */
  limit: ImportLimit | null
  /** Save states stay at the source: only battery saves and memory cards are copied. */
  leaveStates?: boolean
  /** What the pictures of a numbered artwork folder show, by `PlannedArtwork.id`. */
  artwork: Record<string, MediaType>
  /** Artwork whose game is neither in the source nor in the vault comes along and waits for it in
   *  Needs attention. Remembered for the next import of the source. */
  keepUnmatched: boolean
}

/** Everything, a part, or media and details for games that are in the vault. */
export type ImportRoute = 'everything' | 'part' | 'media'

/** A kind of media or a detail. Their names don't overlap. */
export type ImportKind = MediaType | Field

export type ImportRule = 'fill' | 'overwrite' | 'ask' | 'per_kind'

/** `beside` only for media: the new file is added and the main one stays. */
export type KindRule = 'skip' | 'fill' | 'beside' | 'overwrite' | 'ask'

/** `both` only for media: the new one comes in beside the main one, which stays. */
export type CompareAnswer = 'mine' | 'new' | 'both'

export interface ImportAnswer {
  /** `ImportGame.id`. */
  game: string
  kind: ImportKind
  answer: CompareAnswer
}

export type ImportLimit = { system: string } | { games: number[] }

export interface ImportGroupChoice {
  id: string
  /** `null` means that the question isn't answered yet. */
  system: string | null
  included: boolean
}

export interface ImportPlan {
  /** Names the scan. `planImport` and `startImport` refer to it. */
  scanId: string
  source: ImportSource
  choices: ImportChoices
  groups: ImportGroup[]
  /** Counts below already follow `choices`. */
  newGames: number
  existingGames: number
  leftOutGames: number
  /** Missing or changed files of the vault that the source has. The import puts them back. */
  restoredFiles: number
  media: MediaTotal[]
  /** Artwork folders that the launcher only numbers, if chosen games have pictures in them. */
  artwork: PlannedArtwork[]
  /** Artwork whose game isn't there, whatever `keepUnmatched` says. Only on the route
   *  `everything`. */
  unmatched: { files: number; bytes: number }
  systemFiles: string[]
  settings: string[]
  /** Files that aren't copied, by reason. */
  excluded: ExcludedFiles[]
  /** Saved games found in the source. They are copied into the vault too. */
  saves: SavesFound | null
  vaultPath: string
  neededBytes: number
  freeBytes: number
  gameDatabase: boolean
  /** `null` when the source has no arcade games. */
  arcadeList: ArcadeList | null
  /** Why the import can't start yet. Empty when it can. */
  blockers: ImportBlocker[]
  /** Details that games in the vault lack and get. */
  filledDetails: number
  /** Pictures, videos and details of games in the vault that the rule changes. The old ones
   *  stay in the vault. */
  replaced: number
  /** Own edits that stay, where a rule would have replaced them. */
  editsKept: number
  /** Questions of the kinds with the rule `ask`, and those without an answer. They wait in Needs
   *  attention. */
  questions: number
  unanswered: number
  /** Chosen games that look familiar and aren't confirmed. On the routes `everything` and `part`
   *  they come in as games of their own, on the route `media` they wait. */
  familiarGames: number
  /** Route `media`: games that stay in the collection, because the vault doesn't have them. */
  notInVault: number
  /** Titles of the games that come along because a chosen game needs them, such as the parent
   *  of an arcade set. */
  along: string[]
  /** Favourites and custom collections, with how many of their games the import takes. */
  lists: PlannedList[]
  /** Every kind that the collection has, for its rule and the review. */
  kinds: KindPlan[]
}

/** What the import does with one kind, as the choices stand. */
export interface KindPlan {
  kind: ImportKind
  /** Games in the vault where the collection has another one, whatever the rule. */
  differ: number
  /** Files or values that come in, also for new games. Not those that wait for an answer, and
   *  not artwork without a game. */
  planned: number
  /** The size of the planned files. 0 for details. The drive may need more, see `neededBytes`. */
  bytes: number
  /** Games whose value or main file changes. */
  replaced: number
  /** Own edits and chosen main files that stay although the rule is `overwrite`. */
  kept: number
  /** Differences with the rule `ask`, and those without an answer. */
  questions: number
  unanswered: number
}

export type ImportBlocker = 'question' | 'space' | 'no_vault' | 'nothing_new' | 'busy'

export interface ImportSource {
  path: string
  /** Such as `es-de`, or `folders`. */
  product: string
  productName: string
  version: string | null
  /** Why the app thinks so, such as `ES-DE/gamelists`. */
  evidence: string[]
  /** `games_only`: recognised, but its edits and artwork can't be read yet. */
  support: 'full' | 'games_only'
  /** What `games_only` leaves behind. */
  staysBehind: string[]
  /** The other launchers in the folder, which this reading leaves out. */
  others: OtherLibrary[]
}

/** A folder of the collection. In the wizard it is one system. */
export interface ImportGroup {
  id: string
  folder: string
  /** The system's name, or the folder's while the system isn't known. */
  name: string
  /** Chosen or recognised system. `null` asks the person. */
  system: string | null
  /** The best guess when `system` is `null`. */
  suggestion: string | null
  /** What the system or the guess comes from. `null` when the source itself says it. */
  reason: string | null
  included: boolean
  games: number
  /** Games that the import takes. Fewer than `games` is a partial tick. */
  chosen: number
  existingGames: number
  bytes: number
  /** Up to three file names. */
  examples: string[]
  /** Some of its games are taken and it has no system. */
  question: boolean
}

/** Such as `Artwork1` of HyperSpin, which each person fills with what they like. */
export interface PlannedArtwork {
  id: string
  /** The console as the source names it. */
  folder: string
  name: string
  /** Pictures of the chosen games. */
  files: number
  /** Up to three pictures for `sourcePictureUrl`, each with its game. */
  examples: { picture: number; game: string }[]
  /** The person's answer. The import waits for it. */
  kind: MediaType | null
}

/** Favourites or a custom collection of the source. */
export interface PlannedList {
  /** `favourites`, or `collection/<name>`. */
  id: string
  /** Empty for the favourites. */
  name: string
  games: number
  chosen: number
}

export interface MediaTotal {
  kind: MediaType
  files: number
  bytes: number
}

/** The games and lists of a scan, for choosing games. They don't follow the choices. */
export interface ImportCollection {
  games: ImportGame[]
  /** Favourites and custom collections. Empty when the collection has none. */
  lists: ImportList[]
  /** Only lists and media, no game file. */
  noGameFiles: boolean
}

export interface ImportGame {
  /** Its entry key in the source. */
  id: string
  /** `ImportGroup.id`. */
  group: string
  title: string
  region: string | null
  file: string
  bytes: number
  /** `familiar`: same name, another file (see `importMatches`). */
  status: 'new' | 'in_vault' | 'familiar'
  /** The game of the vault with the same file. A game with another file has its suggestion in
   *  `importMatches`. */
  vaultGame: number | null
}

export interface ImportList {
  /** As `PlannedList.id`. */
  id: string
  /** Empty for the favourites. */
  name: string
  /** `ImportGame.id`s. */
  games: string[]
}

/** Text names of `engine::import::match_certainty::Verdict`. */
export type MatchVerdict =
  /** The checksums are the same, such as of a file without its copier header, or those that a
   *  list entry without its file holds. It gives all its details. */
  | 'same_file'
  | 'another_edition'
  /** Can't tell, and the whole name with region is the same. Accepted together per system. */
  | 'same_full_name'
  /** Can't tell, and only the title is the same. Answered one by one. */
  | 'title_only'
  | 'different_game'
  | 'other_system'

/** A game of the collection with the same name as one in the vault, but another file. */
export interface ImportMatch {
  /** `ImportGame.id`. */
  game: string
  vaultGame: GameRef
  verdict: MatchVerdict
  ours: MatchSide
  theirs: MatchSide
}

export interface MatchSide {
  system: string
  region: string | null
  /** `null` when the collection lists the game without its file. */
  file: string | null
  bytes: number | null
  checksum: string | null
  /** The entry of the game database, such as `Marble Ferry (Europe)`. `null` when it isn't
   *  listed or there is no game database. */
  known: string | null
  /** Ours: a file of the vault for `pictureUrl`. Theirs: a picture of the collection for
   *  `sourcePictureUrl`. */
  cover: number | null
}

/** One difference for a kind with the rule `ask`. */
export interface ImportQuestion {
  /** `ImportGame.id`. */
  game: string
  vaultGame: GameRef
  kind: ImportKind
  mine: CompareSide
  theirs: CompareSide
  /** The vault's value is the person's own edit. */
  edited: boolean
}

/** Text for a detail, a picture for media: as in `MatchSide.cover`. */
export interface CompareSide {
  text: string | null
  picture: number | null
}

/** What Undo this import would do, as `engine::import::ImportUndo`. `undoImport` takes it back
 *  as the person saw it. */
export interface UndoImportPreview {
  operation: number
  /** Games that leave the vault. */
  gamesAdded: number
  /** Games of the vault whose pictures and details go back to how they were. */
  gamesChanged: number
  /** Titles of games edited since the import. Undo takes those edits back too. */
  editedSince: string[]
  editedGames: number[]
  /** Titles of games that end without a cover or another kind of picture, because the person
   *  removed the others they had. */
  leftWithout: string[]
  /** BIOS files that came with the import. They stay. */
  systemFilesStay: number
}

export interface ExcludedFiles {
  /** `key`: a file that unlocks encrypted games. It never travels. */
  reason: 'login' | 'key' | 'unknown_type' | 'unreadable' | 'left_out'
  files: number
  examples: string[]
}

// ---------------------------------------------------------------- Export

export interface Drive {
  path: string
  name: string
  kind: 'card' | 'drive' | 'network'
  fileSystem: string | null
  /** An offline share has no sizes. */
  online: boolean
  freeBytes: number | null
}

/** What the engine sees at a folder before anything is planned. */
export interface Destination {
  path: string
  name: string
  fileSystem: string | null
  online: boolean
  freeBytes: number | null
  detected: Detected | null
  problem: DestinationProblem | null
}

/** What a folder is to the remembered destinations. */
export interface KnownPlace {
  /** `remembered`: this destination, by the mark of its card. `twin`: its mark, but on another
   *  drive or while its card is still at its place, so ask whether it is the card or a copy.
   *  `copy`: it looks like this one, but its mark can't prove it, so ask whether it is the card.
   *  `set_up_again`: this one's place without the app's record. */
  found: 'new' | 'remembered' | 'twin' | 'copy' | 'set_up_again'
  destinationId: number | null
  name: string | null
}

/** A remembered destination as step 1 of Export shows it. */
export interface Remembered {
  id: number
  name: string
  path: string
  /** Target ids, in the order they are written. */
  apps: string[]
  /** Consoles whose every game goes there. */
  systems: string[]
  /** Games chosen one by one. */
  singleGames: number
  /** When its last export finished, or when it was remembered. */
  exportedAt: string
  /** `ready`: its card is there. `away`: not connected. `no_record`: connected, without a record
   *  of this vault, such as another card or one set up again. `other_mark`: the card there carries
   *  another mark, so the person says whether it is the card. `other_drive`: its mark on another
   *  drive, such as a copy, so the person says it, too. `no_mark`: written before marks, so it
   *  needs one export first. */
  card: 'ready' | 'away' | 'no_record' | 'other_mark' | 'other_drive' | 'no_mark'
  /** Counted from the vault alone: games to add, no longer chosen, and changed since. */
  waiting: { added: number; gone: number; changed: number }
}

/** The software that a folder is prepared for. */
export interface Detected {
  /** `null` when several versions of the product fit, so the person chooses one. */
  targetId: string | null
  product: string
  name: string
  version: string | null
  evidence: string[]
  /** The other launchers in the folder. */
  others: OtherLibrary[]
}

export type DestinationProblem =
  | 'offline'
  | 'read_only'
  | 'in_vault'
  | 'in_source'
  /** Another part of the same export goes there. */
  | 'overlap'
  /** It is, or lies in, the folder of another program, such as Steam's. */
  | 'other_program'
  /** It is, or lies in, a ready-made pack such as CoinOPS. */
  | 'ready_made'
  /** The handheld has to start once with this card first. */
  | 'not_prepared'
  /** Recognised, but there are no rules to write it. */
  | 'unsupported'

/** Parts of a library that can have a folder of their own. */
export type LibraryPart = 'games' | 'pictures' | 'lists'
export type LibraryFolders = Partial<Record<LibraryPart, string>>

/** Where an export puts one part, for a launcher that doesn't need everything in one folder. */
export interface ExportFolder {
  part: LibraryPart
  /** `null` when the launcher keeps this part elsewhere and nothing says where. */
  path: string | null
  /** The request has to name it, because the location alone doesn't lead there. */
  isApart: boolean
  freeBytes: number | null
  problem: DestinationProblem | null
}

export interface ExportTarget {
  id: string
  name: string
  /** Variants of one product share it, such as ES-DE on Linux and on Android. */
  product: string
  productName: string
  runsOn: string[]
  /** It finds artwork by itself, which works best with names of the game database. */
  nameFromDatabase: boolean
  /** `null` when nobody has tried it on the real thing. */
  tried: { version: string; device: string; date: string } | null
}

/** Ticks of the export. A whole system stays small however many games it has. */
export interface ExportScope {
  /** Systems with every game ticked. */
  systems: string[]
  /** Games ticked beyond those systems. */
  added: number[]
  /** Games unticked inside those systems. */
  removed: number[]
}

export interface ExportRequest {
  path: string
  targetId: string
  /** Parts that go to a folder of their own. */
  folders?: LibraryFolders
  /** The root as the device names it, such as `/storage/1A2B-3C4D`, when the person said so. */
  deviceRoot?: string
  /** The command that starts a game, such as `/usr/bin/retroarch -L {core} {file}`. */
  launchCommand?: string
  scope: ExportScope
  /** Kinds of media to copy. */
  media: MediaType[]
  /** Name games after the game database. Only for a target with `nameFromDatabase`. */
  databaseNames?: boolean
  answers: ConflictAnswer[]
  /** Causes of warnings the person accepts, such as a missing BIOS. */
  acceptedRisks: string[]
  /** Ids of the game lists that go along. */
  gameLists?: number[]
  /** A yes to switching the lists on in the launcher's settings, which changes them. */
  switchOnLists?: boolean
  /** When the export updates a remembered destination. */
  update?: UpdateRequest
  /** The other apps at the destination, planned together with this one. */
  apps?: ExportRequest[]
}

export interface UpdateRequest {
  destination: number
  /** Games no longer chosen whose files the person agreed to remove. */
  remove: number[]
}

export interface ExportTotal {
  games: number
  bytes: number
}

export type ConflictAnswer = { path: string } & (
  { action: 'keep' } | { action: 'replace'; shown: ShownFile }
)

/** A file at the destination as the plan found it. A yes counts for this file only. */
export interface ShownFile {
  path: string
  size: number
  sha256: string
}

export interface ExportPlan {
  id: string
  request: ExportRequest
  outcome: 'ready' | 'warnings' | 'blocked' | 'up_to_date'
  blockers: ExportBlocker[]
  /** Good to know about the place, such as a second card. They stop nothing. */
  notices: string[]
  target: ExportTarget
  /** Ticked games that will be at the destination afterwards. */
  games: number
  newGames: number
  /** Ticked games that can't be exported. */
  excludedGames: number
  bytes: number
  freeBytes: number
  /** One for each drive that is written to. Folders on one drive count together. */
  drives: ExportDrive[]
  systems: ExportSystem[]
  media: ExportMedia[]
  /** Names of BIOS and support files that go along. */
  systemFiles: string[]
  /** What stays in the vault. The person's own edits come first. */
  losses: Loss[]
  warnings: ExportWarning[]
  files: Record<PlannedFileState, number>
  conflicts: Conflict[]
  /** Games whose cover isn't simply the first one of their source: how many, and the first rows. */
  covers: { total: number; rows: ChosenCover[] }
  /** What no source settles, so it is no warning. */
  notKnown: NotKnown[]
  /** `null` when no arcade game is chosen. */
  arcadeList: ArcadeList | null
  /** What changed since the last export to a remembered destination. */
  update?: ExportUpdate
  /** Every game list of the vault, and what the chosen ones will be at the destination. */
  gameLists: ExportList[]
  /** The launcher's settings file, when it doesn't show some of the chosen lists yet. */
  switch: ExportSwitch | null
  /** The reviews of the other apps at the destination, written after this one in this order.
   *  `request.apps` has their requests. `startExport` with any of their ids writes them all, and
   *  only when none of them is blocked. */
  apps?: ExportPlan[]
}

export interface ExportList {
  id: number
  name: string
  chosen: boolean
  /** Where its file goes. */
  place: string | null
  /** Why it can't go along. */
  why: string | null
  /** How many games its file names. */
  entries: number
  missing: MissingGame[]
  /** What the launcher does instead of keeping its order. */
  order: string | null
  /** The target has no game lists at all, so only the games can go. */
  noLists: boolean
}

/** A game of a list that won't be at the destination. Without a reason the export can take it. */
export interface MissingGame {
  id: number
  title: string
  reason: string | null
}

export interface ExportSwitch {
  place: string
  /** The chosen lists that it doesn't show yet. */
  names: string[]
  /** Before the launcher's first start it isn't there, and nothing can be switched on. */
  isThere: boolean
}

export interface ExportUpdate {
  /** The remembered destination's name. */
  destination: string
  /** Games that aren't there yet. */
  addedGames: number
  /** Games that are there and change, also only in a list or by a new place. */
  changedGames: number
  /** Games with files there that nothing chosen needs: no longer chosen, or left at an old
   *  place. They stay until the person says yes. */
  leftOver: GoneGame[]
  /** What came back from the destination before this review. Only in the review of its first
   *  app, as it is the whole destination's. */
  changesBack?: ChangesBack
  /** The saves there that came into the vault before this review, as `changesBack`. */
  saves?: SavesBackup
}

/** What the backup of saves at the start of an update review did (D-113). */
/** The saved games of a source. */
export interface SavesFound {
  files: number
  place: string
  /** How many the vault has after the import. */
  inVault: number
  states: number
  /** Save states that stay there, as the person asked. */
  statesLeft: number
  bytes: number
  /** Places that may hold saves too, and whose files stay there. */
  leftOut: string[]
}

export interface SavesBackup {
  destinationId: number
  /** What Undo takes back. `null` when nothing new came. */
  backupId: number | null
  /** The copies that came into the vault. */
  copies: BackedUp[]
  /** Copies of saves that changed here and at another place since. Both stay, and a question in
   *  Needs attention asks which is newer. */
  asked: BackedUp[]
  /** Saves that are there, changed or not. */
  found: number
  /** How many of them the vault has. */
  inVault: number
  /** Whether save states come along. */
  states: boolean
  /** Save states left there, as the person asked. */
  statesLeft: number
  /** Files and folders that couldn't be read or copied. */
  unreadable: string[]
  /** How much more room the vault's drive needs. Then no save was copied. */
  missingBytes: number
  /** Games whose saves there have an older name, which the update changes. */
  renamed: RenamedSave[]
  /** Folders left out, because no source settles which saves they hold. */
  leftOut: string[]
  /** The app doesn’t know where the apps there keep saves, so none were looked for. */
  noPlace: boolean
  /** Links there, which aren't followed. Saves behind them were not copied. */
  links: string[]
  /** Files with console keys there, which are never copied. */
  keys: string[]
}

export interface BackedUp {
  id: number
  gameId: number | null
  /** `null` for a memory card or a save of no single game. */
  title: string | null
  name: string
  kind: SaveKind
}

export interface RenamedSave {
  gameId: number
  title: string
  save: string
}

/** `save` is battery memory or a memory card, `state` a save state. */
export type SaveKind = 'save' | 'state'

/** One copy of a save in the vault. */
export interface SaveCopy {
  id: number
  release: number | null
  system: string
  kind: SaveKind
  name: string
  foundAt: string
  /** The destination or source, by the name it had then. */
  cameFrom: string
  broughtAt: string
  /** The backup that brought it. */
  backup: number
  size: number
  path: string
  /** The latest of its save, as far as the app can tell. */
  newest: boolean
  /** A question asks whether it is newer than the newest one. */
  asked: boolean
}

export interface ChangesBack {
  /** Games whose favourite mark came back. */
  favourites: number
  /** Games with plays or play time added, or played later than the vault knew. */
  played: number
  /** New questions in Needs attention: titles changed there, favourites against an edit. */
  questions: number
  /** What the destination can't give back. */
  cannot: Field[]
  /** Lists there that couldn't be read, as the person names them. */
  unreadable: string[]
  /** For `undoChangesBack`. `null` when nothing came back. */
  change: number | null
}

export interface GoneGame {
  id: number
  title: string
  system: string
  /** Still chosen, and the files are at an old place. */
  chosen: boolean
  /** Files that go with a yes. */
  files: number
  /** Files that someone changed there. They stay. */
  changed: string[]
  remove: boolean
}

export interface ExportDrive {
  path: string
  bytes: number
  freeBytes: number
}

export interface NotKnown {
  text: string
  games: number
}

export interface ChosenCover {
  game: string
  /** File name in the vault. */
  cover: string
  /** The person made it the main one. Otherwise the main one can't be used. */
  chosen: boolean
}

export type ExportBlocker =
  | { cause: 'nothing_chosen' }
  /** `folder` says where, when the export writes to several. */
  | { cause: 'space'; missingBytes: number; folder?: string }
  | { cause: 'file_too_large'; name: string }
  | { cause: 'program_open'; name: string }
  | { cause: 'conflicts'; files: number }
  /** A warning with `needsAnswer` isn't answered yet. */
  | { cause: 'risk'; id: string }
  /** The lists hold absolute paths, so the export needs `deviceRoot`. */
  | { cause: 'device_root'; example: string; why?: string }
  /** Nothing at the destination starts the games, so the export needs `launchCommand`. */
  | { cause: 'launch_command'; example: string; why?: string }
  /** The games belong in another folder, and `text` names it. */
  | { cause: 'other_folder'; text: string }
  | { cause: 'busy' }

export interface ExportSystem {
  system: string
  /** Name of its folder at the destination. */
  folder: string | null
  chosen: number
  total: number
  bytes: number
  /** Why the target can't use this system, or `null`. */
  unsupported: string | null
}

export interface ExportMedia {
  kind: MediaType
  files: number
  bytes: number
  /** The target has a place for it. */
  supported: boolean
}

export interface Loss {
  /** `edit`: a detail the person changed. `field` and `media`: the target has no place for it.
   *  `changed`: it arrives, and may look different. `alternate`: only the main one of several
   *  shows. `renamed`: the file gets another name there. `unknown`: fields that only the old
   *  library knows. */
  kind: 'edit' | 'field' | 'media' | 'changed' | 'alternate' | 'renamed' | 'unknown'
  field: Field | null
  mediaKind: MediaType | null
  games: number
  /** One game to show: the vault's value and what the destination will show. */
  example: { title: string; vault: string; destination: string } | null
  /** What changes, for `changed`, and the names of the fields, for `unknown`. */
  detail: string | null
}

/** Games that may not start or show as they should, grouped by one cause. */
export interface ExportWarning {
  id: string
  cause: 'system_file' | 'file_format' | 'playlist' | 'arcade_set' | 'same_name' | 'excluded'
  text: string
  games: number
  examples: GameRef[]
  /** Set when a file would solve it. */
  locate: LocateTarget | null
  /** The export waits until the person accepts it, adds the file or leaves the games out. */
  needsAnswer: boolean
}

export type PlannedFileState = 'new' | 'identical' | 'updated' | 'excluded' | 'conflicting'

export interface PlannedFile {
  /** Relative to the destination, or the whole path in a folder of its own. */
  path: string
  state: PlannedFileState
  bytes: number
  title: string | null
  /** Why it is excluded or conflicting, or which files have to make room for it. */
  reason: string | null
  /** Size of the file that an update replaces. */
  bytesBefore: number | null
}

export interface Conflict {
  /** Names the file in an answer. */
  path: string
  /** What the person sees of it. */
  place: string
  title: string | null
  vaultBytes: number
  destinationBytes: number
  /** Why the person is asked, such as a file that belongs to another game. */
  reason: string
  /** `null` when it can't be replaced, such as a folder with the name of the file. */
  shown: ShownFile | null
  answer: 'keep' | 'replace' | null
}

// ---------------------------------------------------------------- Copying, reports and activity

export type OperationState = 'running' | 'interrupted' | 'partial' | 'done' | 'discarded'

/** An import or export while it copies, and as a line in Activity. */
export interface Operation {
  id: number
  kind: 'import' | 'export'
  state: OperationState
  place: string
  productName: string
  startedAt: string
  endedAt: string | null
  games: number
  doneBytes: number
  totalBytes: number
  /** Only while running, like `system`. `null` before the first file, while all is compared. */
  stage: 'copying' | 'checking' | 'lists' | null
  system: string | null
  /** The last file whose copy was checked. */
  lastFile: string | null
  /** `null` until it is reliable. */
  secondsLeft: number | null
  /** Why it was interrupted. `null` in every other state, and when the app itself ended. */
  stopped: Stopped | null
  /** Systems of an import in the order they are copied. Those before `system` are done. Empty for
   *  an export. */
  systems: string[]
}

export interface Stopped {
  reason: 'person' | 'disk_full' | 'drive_gone' | 'source_changed' | 'other'
  /** The place that is gone, or the message of the error. */
  detail: string
}

export interface DiscardPreview {
  files: number
  bytes: number
  /** Folders with the unfinished copies. */
  places: string[]
  /** The destination isn't connected. A copy may still be in `places`. */
  offline: boolean
}

export interface Report {
  /** What the person has to know about an export before anything else. */
  firstLine: string | null
  operation: Operation
  /** Exact root folder. */
  root: string
  /** Parts of an export that have a folder of their own. */
  folders: LibraryFolders
  gamesAdded: number
  filesWritten: number
  filesIdentical: number
  filesUpdated: number
  skipped: ReportItem[]
  renamed: ReportItem[]
  failed: ReportItem[]
  losses: Loss[]
  saves: SavesFound | null
  /** What to do at the destination, three at most. */
  steps: string[]
  /** For "Games not showing up?". */
  help: string[]
  /** What an export was about, to do the same again. Without answers and accepted risks,
   *  because the destination has changed since. */
  request: ExportRequest | null
  /** The remembered destination that an export updated. */
  updated: number | null
  /** Only for an import: games of the vault that got media or details, details filled in,
   *  pictures and details replaced, and questions that wait in Needs attention. */
  gamesUpdated: number
  filledDetails: number
  replaced: number
  later: number
  /** Artwork that found its game in the vault, and artwork whose game isn't there and that stayed
   *  at the source. */
  artworkLinked: number
  artworkLeftOut: number
  /** `possible` until the next import starts. `null` for an export, and when it is too late. */
  undo: 'possible' | 'undone' | null
}

export interface ReportItem {
  name: string
  detail: string
}

// ---------------------------------------------------------------- Needs attention

export interface Attention {
  problems: Problem[]
  questions: QuestionGroup[]
  /** Hidden unless they were asked for. */
  ignored: number
  /** Questions that the vault itself can answer, with `settleQuestions`. */
  certain: number
  /** The last answers can be taken back. */
  canUndo: boolean
  lastCheck: CheckResult | null
}

/** One cause, however many games it affects. */
export interface Problem {
  id: string
  kind: 'missing' | 'changed'
  /** File that is missing or changed. */
  name: string
  system: string | null
  games: number
  examples: GameRef[]
  consequence: string
  evidence: string
  expected: FileFacts | null
  current: FileFacts | null
  /** For missing files. A changed file can also be accepted as it is now. */
  locate: LocateTarget
  ignored: boolean
}

export interface FileFacts {
  path: string
  bytes: number
  sha256: string | null
  changedAt: string | null
}

export interface QuestionGroup {
  id: string
  kind: QuestionKind
  questions: Question[]
}

/** Kinds of the catalog's `questions` table. */
export type QuestionKind =
  'field' | 'better-detail' | 'media' | 'unmatched-media' | 'file-name-match' | 'save'

export interface Question {
  id: number
  kind: QuestionKind
  game: GameRef | null
  /** What a picture or another media file shows. */
  shows: MediaType | null
  /** The game's name in the name of a picture without a game. */
  about: string | null
  /** What the vault has now. */
  current: QuestionSide | null
  /** What came in or is suggested. */
  incoming: QuestionSide
  evidence: string
  ignored: boolean
}

export interface QuestionSide {
  text: string
  field: Field | null
  /** A picture to compare, for `pictureUrl`. */
  fileId: number | null
  source: string | null
}

export type Answer = 'accept' | 'reject' | 'ignore' | 'restore'

export interface CheckResult {
  finishedAt: string
  files: number
  missing: number
  changed: number
  /** Files that couldn't be checked, such as on a drive that was removed. */
  unchecked: number
}

// ---------------------------------------------------------------- Settings

/** The optional download that recognises known games. */
export interface GameDatabase {
  installed: { version: string; bytes: number } | null
  /** What can be downloaded, or `null` when it is already here. */
  offer: { version: string; bytes: number; source: string } | null
}

/** One game database in Settings. Their order says which one fills in a detail where two
 *  differ. */
export interface Database {
  /** `project`, or the number of an added one. */
  id: string
  name: string
  /** The project's own, a download from `source`, or a file from the person's computer. */
  kind: 'project' | 'download' | 'file'
  source: string | null
  consoles: number
  /** Each edition and disc of a game counts once. */
  games: number
  bytes: number
  version: string
  /** `null` when the file doesn't say. */
  licence: string | null
  /** Where it came from and on which terms, for the credits. */
  credit: string
  /** The details that it can fill in. */
  fields: Field[]
  /** An earlier version of the app read its arcade list, which has to be read again before the
   *  content of games can be compared with it. */
  readAgain: boolean
  /** Whether its site has a newer version, as the last check found. `null` before a check,
   *  and for a file. */
  newer: boolean | null
  /** What an update downloads, as its site says. */
  size: string | null
  /** Check now couldn't reach its site. */
  unreachable: boolean
}

/** What one database knows of the games in the vault, whatever the others know. */
export interface DatabaseKnown {
  games: number
  /** Those of them that it knows by their file name only. */
  byName: number
  /** The empty details that it can fill in. */
  details: number
  /** The games that have them. */
  unfilled: number
}

/** A game that a changed database would match differently. */
export interface DatabaseChange {
  questionId: number
  game: GameRef
  /** The entry that it is matched with now, `null` while it has none. */
  now: string | null
  /** The name of its file, for a game without a match. */
  file: string
  after: string
  /** The title that it gets, `null` when it keeps its own. */
  title: string | null
  /** The person edited its title, and that stays. */
  edited: boolean
  /** The person chose its present match, so it isn't ticked. */
  chosen: boolean
}

/** A vault that waits for its copies of the databases that earlier versions kept. */
export interface WaitingVault {
  id: string
  name: string
}

/** What a database file that the person dropped or picked brings, before it is added. */
export interface DatabaseFile {
  name: string
  consoles: DatabaseConsole[]
  /** Files such as `catver.ini`, with details of arcade sets by name. */
  support: { name: string; sets: number }[]
  /** Files in it that are no list or could not be read. */
  skipped: { name: string; reason: string }[]
}

/** A database that the app may download from its own site, or one whose site refuses apps,
 *  which the person downloads in the browser (`how` is `person`). */
export interface DatabaseSource {
  id: string
  name: string
  content: string
  /** Where the app fetches it, or the page where the person does. */
  address: string
  licence: string
  size: string
  credit: string
  how: 'redump' | 'libretro' | 'arcade' | 'mameRelease' | 'person'
  site: string
}

/** The lists of one console, as their names call it. */
export interface DatabaseConsole {
  name: string
  /** The suggested system, `null` when the name says nothing the app knows. */
  system: string | null
  lists: number
  /** Each edition and disc of a game counts once. */
  games: number
}

export interface Credit {
  name: string
  licence: string
  url: string
  kind: 'app' | 'data' | 'library'
}

// ---------------------------------------------------------------- Find artwork and details

/** What a lookup can look for: the kinds of picture of the libretro thumbnails, and details. */
export type FindKind = 'cover' | 'screenshot' | 'title_screen' | 'logo' | 'details'

export interface LookupSetup {
  games: SetupGame[]
  /** How many of the games lack each kind, in the order offered. */
  missing: [FindKind, number][]
  sites: OnlineSource[]
  /** A game database or database file is there, so details can be filled. */
  databases: boolean
}

export interface SetupGame {
  id: number
  title: string
  system: string
  lacks: FindKind[]
}

/** A site that the app may ask online. ScreenScraper is set aside (D-118). */
export interface OnlineSource {
  id: string
  name: string
  /** What leaves the computer: `game-names`, `consoles`, `app`. */
  sends: string[]
  licence: string
  /** `null` until the person answered. After "Not now" only Settings asks again. */
  allowed: boolean | null
  /** The request for the cover of the first game, exactly as it would be sent. */
  example: string | null
  /** UTC until which the site asked not to be asked. */
  waitsUntil: string | null
}

export interface LookupRequest {
  games: number[]
  kinds: MediaType[]
  details: boolean
  /** Where the person started: `one`, `ticked` or `filter:<kind>`. */
  scope: string
}

/** `closed`: it ran when the app closed, and goes on with Continue. */
export type LookupState = 'running' | 'waiting' | 'stopped' | 'closed' | 'finished' | 'undone'

export interface LookupStatus {
  state: LookupState
  scope: string
  games: number
  kinds: MediaType[]
  details: boolean
  startedAt: string
  sites: SiteProgress[]
  sameFile: number
  toCheck: number
  nothing: number
  /** It waits until the games are recognised to fill their details. */
  recognising: boolean
  /** Questions of this lookup that wait for an answer. */
  open: number
  /** Why it stopped by itself, such as no connection. */
  error: string | null
}

export interface SiteProgress {
  /** A site's id, or `databases`. */
  id: string
  asked: number
  total: number
  /** No remaining site has a daily limit; a site may still ask to wait. */
  waitsUntil: string | null
}

export type Verdict = 'same_file' | 'known' | 'same_name' | 'title_only' | 'nothing' | 'queued'

export interface FoundGame {
  id: number
  title: string
  system: string
  region: string | null
  verdict: Verdict
  /** The person's answer to a match by name. */
  answer: 'yes' | 'no' | null
  /** The questions of a match by name, answered together. */
  questions: number[]
  file: string | null
  fields: FoundValue[]
  pictures: FoundPicture[]
  credits: FoundCredit[]
}

export interface FoundValue {
  field: Field
  /** The game's own value, `null` where it was empty. */
  mine: string | null
  found: string
  edited: boolean
  /** It was empty, and the lookup filled it. */
  gap: boolean
  /** The game shows the found value. */
  taken: boolean
  /** The database that gave it. */
  by: string
}

export interface FoundPicture {
  /** The site's name of the picture. */
  id: string
  kind: MediaType
  how: 'same_file' | 'same_name' | 'title_only'
  site: string
  placed: 'waiting' | 'refused' | 'out' | 'beside' | 'main'
  /** Found beside one of its kind that the game has. */
  beside: boolean
  /** In the vault, for `pictureUrl`. */
  fileId: number | null
  /** Waiting in the cache, for `foundPictureUrl`. */
  question: number | null
  /** The game's own main picture of the kind. */
  yours: number | null
  chosen: boolean
}

export interface FoundCredit {
  site: string
  by: string[]
  /** Fields and kinds that came from it. */
  what: string[]
  id: string | null
  at: string
  licence: string | null
}

export type FoundChoice =
  | { about: 'picture'; id: string; take: 'leave' | 'beside' | 'main' }
  | { about: 'field'; field: Field; take: boolean }
