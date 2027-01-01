// The one border between the window and the engine.
//
// `Api` lists every command and event. The app talks to Rust through `tauri`, where a method such
// as `listGames(query, offset, limit)` is the command `list_games` with those argument names.
// `npm run dev` in a browser and all tests use the invented vault in `mock/` instead.
// Screens import `api` from here and never call `invoke` themselves.

import { convertFileSrc, invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { getCurrentWindow } from '@tauri-apps/api/window'
import type * as T from './types'

/** Ends a subscription. */
export type Stop = () => void

export interface Api {
  // App and computer
  /** The answer comes from the engine, so it also proves that the border works. */
  appInfo(): Promise<T.AppInfo>
  /** The system's own dialogs. `null` when the person cancels. */
  pickFolder(title: string): Promise<string | null>
  pickFile(title: string, extensions: string[]): Promise<string | null>
  pickSaveFile(title: string, name: string): Promise<string | null>
  /** Shows a managed file in the file manager. */
  showFile(fileId: number): Promise<void>
  showFolder(path: string): Promise<void>
  /** Opens a managed file with the computer's own program, for example a video. */
  openFile(fileId: number): Promise<void>
  credits(): Promise<T.Credit[]>
  showLogs(): Promise<void>
  /** Asks GitHub for the newest release when the person presses the button. Nothing is
   *  downloaded. Rejects without a connection. */
  checkNewVersion(): Promise<T.NewVersion>
  /** Opens the page of the newest release in the browser. */
  showNewVersion(): Promise<void>

  // Vault
  /** Opens the vault of the last session, or says why it can't. */
  openLastVault(): Promise<T.VaultState>
  openVault(path: string): Promise<T.VaultState>
  createVault(path: string): Promise<T.VaultState>
  /** Opens the moved folder. Refused when it is a different vault. */
  locateMovedVault(path: string): Promise<T.VaultState>
  recentVaults(): Promise<T.Vault[]>
  /** Also works for a vault that doesn't open. Files stay as they are. */
  restoreBackup(vaultPath: string, backupId: string): Promise<T.VaultState>
  vaultStorage(): Promise<T.VaultStorage>
  /** Rebuilds the search index and thumbnails. Reports `rebuild` progress. */
  rebuildSearch(): Promise<void>
  exportJson(path: string): Promise<void>

  // Library
  librarySummary(): Promise<T.LibrarySummary>
  /** Every known system, for choosing one. */
  allSystems(): Promise<T.System[]>
  listGames(query: T.GameQuery, offset: number, limit: number): Promise<T.GamePage>
  /** Ids of all matching games in list order, for ranges and Select all. */
  gameIds(query: T.GameQuery): Promise<number[]>
  gameDetails(gameId: number): Promise<T.GameDetails>
  saveDetails(gameId: number, changes: T.DetailChanges): Promise<T.GameDetails>
  /** Address of a picture. `small` is a thumbnail, `full` the original. */
  pictureUrl(fileId: number, size: 'small' | 'full'): string
  /** Makes a file the main one of a kind. A screenshot can become the cover. */
  setMainMedia(mediaId: number, kind: T.MediaType): Promise<T.GameDetails>
  /** Copies a file into the vault. Refused when its content isn't of that kind. */
  addMedia(gameId: number, kind: T.MediaType, path: string): Promise<T.GameDetails>
  /** The pictures of a kind or the values of a detail, the one in use marked. */
  alternatives(gameId: number, kind: T.AlternativeKind): Promise<T.Alternative[]>
  /** How many values each detail has, for those with more than one. */
  valueCounts(gameId: number): Promise<Partial<Record<T.Field, number>>>
  /** Uses one. A value other than the imported one becomes the person's own. */
  chooseAlternative(gameId: number, kind: T.AlternativeKind, pick: T.Pick): Promise<T.Chosen>
  /** Removes one from the game. A picture's file stays in the vault until the app closes. No
   *  import brings it back. */
  removeAlternative(gameId: number, kind: T.AlternativeKind, pick: T.Pick): Promise<T.Chosen>
  /** Takes back a removal of alternatives until the app closes, or a choice while it is the last
   *  change. */
  undoAlternative(change: number): Promise<void>
  /** The libraries, and for pictures the regions, that ticked games have something from. */
  choiceOptions(gameIds: number[], kind: T.AlternativeKind): Promise<T.ChoiceOption[]>
  /** What `applyChoice` would do. Nothing changes. */
  previewChoice(gameIds: number[], kind: T.AlternativeKind, among: T.Among): Promise<T.ChoiceCounts>
  /** Uses the picture or value from `among` for ticked games, as one change for `undoChange`.
   *  Games where the person chose one themselves stay as they are. */
  applyChoice(gameIds: number[], kind: T.AlternativeKind, among: T.Among): Promise<void>

  // Several games
  setFavorite(gameIds: number[], favorite: boolean): Promise<void>
  /** Tags of these games, counting only them. */
  tagsOf(gameIds: number[]): Promise<T.Tag[]>
  /** Tags by name. A new name creates the tag. */
  changeTags(gameIds: number[], add: string[], remove: string[]): Promise<void>
  renameTag(tagId: number, name: string): Promise<void>
  deleteTag(tagId: number): Promise<void>
  changeSystem(gameIds: number[], system: string): Promise<void>
  /** Takes `LibrarySummary.lastChange` back. */
  undoChange(): Promise<void>
  /** Takes back what came back before the review of an update, by `ChangesBack.change`. Refused
   *  once another change came after it. */
  undoChangesBack(changeId: number): Promise<void>
  removalPreview(gameIds: number[]): Promise<T.RemovalPreview>
  removeGames(gameIds: number[]): Promise<void>

  // Game lists
  /** A list by hand with these games, or by rule with the search and filters of `rule`.
   *  Refused when another list has the name. Answers with its id. */
  newGameList(name: string, rule: T.GameQuery | null, gameIds: number[]): Promise<number>
  renameGameList(listId: number, name: string): Promise<void>
  /** Deletes the list only. Its games and their tags stay. */
  deleteGameList(listId: number): Promise<void>
  /** Adds games at the end of a list by hand. A game that is in it keeps its place. */
  addToGameList(listId: number, gameIds: number[]): Promise<void>
  /** Puts a game of a list by hand at place `to`, counted from 0. Sends no `onLibraryChanged`,
   *  because no number changes. */
  moveInGameList(listId: number, gameId: number, to: number): Promise<void>
  removeFromGameList(listId: number, gameIds: number[]): Promise<void>
  /** Its games in its order. A list by rule is in title order. */
  gameListGames(listId: number, offset: number, limit: number): Promise<T.GamePage>
  /** Collections of imported sources that wait for a yes or a no. */
  listOffers(): Promise<T.ListOffer[]>
  acceptListOffer(sourceId: number, name: string, listName: string): Promise<number>
  /** It comes again only when its source has it with other games. */
  declineListOffer(sourceId: number, name: string): Promise<void>

  // System files
  /** `exportTarget` is the target of an export that asks for the file. Without it the last
   *  export decides what is missing. The same holds for the details and for locating files. */
  systemFiles(exportTarget?: string): Promise<T.SystemFileRow[]>
  systemFileDetails(id: string, exportTarget?: string): Promise<T.SystemFileDetails>
  /** Every game that depends on it. The details have only the first of them. */
  systemFileGames(id: string, exportTarget?: string): Promise<T.GameRef[]>

  // Locate a file
  /** Compares one file with what is missing. Changes nothing. */
  checkFile(target: T.LocateTarget, path: string, exportTarget?: string): Promise<T.LocateMatch>
  /** Looks through a folder for everything that is missing, with `scan` progress. Changes
   *  nothing. */
  findMissingFiles(folder: string, exportTarget?: string): Promise<T.LocateMatch[]>
  /** Copies the files the person agreed to into the vault. */
  acceptFiles(matches: T.LocateMatch[], exportTarget?: string): Promise<void>

  // Import
  /** Reads a source and reports `scan` progress. Rejects with `source_*` or `cancelled`. */
  scanSource(request: T.ScanRequest): Promise<T.ImportPlan>
  cancelTask(task: T.TaskName): Promise<void>
  /** Skyscraper's cache on this computer, offered as a source of media and details. `null`
   *  without one. */
  skyscraperCache(): Promise<string | null>
  /** The same scan with other choices. */
  planImport(scanId: string, choices: T.ImportChoices): Promise<T.ImportPlan>
  /** Answers at once, before any file is compared. A chosen `newVaultPath` is created first, and
   *  `onVaultChanged` tells before the answer. */
  startImport(scanId: string, choices: T.ImportChoices): Promise<T.Operation>
  /** The games and lists of a scan, all at once, for choosing and searching in the window.
   *  `groups` are the folders with the systems the window shows now. */
  importGames(scanId: string, groups: T.ImportGroupChoice[]): Promise<T.ImportCollection>
  /** Games of the collection with the name of a game of the vault but another file, with how
   *  sure the app is: the surest game of their own system, or one of another system to say why
   *  it isn't one, for the systems of `groups`. Reads their files with `scan` progress. The
   *  summary and the import go by the matches it showed last. */
  importMatches(scanId: string, groups: T.ImportGroupChoice[]): Promise<T.ImportMatch[]>
  /** Old and new side by side for every kind with the rule `ask`, under these choices. */
  importQuestions(scanId: string, choices: T.ImportChoices): Promise<T.ImportQuestion[]>
  /** Address of a picture of the collection, as `MatchSide.cover` and `CompareSide.picture`
   *  name it. Nothing is copied for it. */
  sourcePictureUrl(scanId: string, pictureId: number): string
  /** What Undo this import would take back. */
  undoImportPreview(operationId: number): Promise<T.UndoImportPreview>
  /** Removes the games the import added and brings back every main picture and detail from
   *  before. `preview` is the one the person confirmed: refused when other games were edited
   *  since, and once another import has started. */
  undoImport(preview: T.UndoImportPreview): Promise<void>
  /** The person's own list of arcade sets, or none. The open vault remembers it, and before the
   *  first import the new one will. Imports and exports planned from now on use it. */
  chooseArcadeList(path: string | null): Promise<void>

  // Export
  drives(): Promise<T.Drive[]>
  inspectDestination(path: string): Promise<T.Destination>
  exportTargets(): Promise<T.ExportTarget[]>
  /** Every remembered destination with what waits for it, counted from the vault alone, and
   *  whether its card is there. */
  rememberedDestinations(): Promise<T.Remembered[]>
  /** How many remembered destinations have something waiting, counted from the vault alone.
   *  Reads no card, so it is quick enough for the header. */
  destinationsWaiting(): Promise<number>
  /** Remembers the destination of an export in Activity. Answers with its id. */
  rememberDestination(operationId: number, name: string): Promise<number>
  /** Which remembered destination a folder is, by the mark of its card. Changes nothing. */
  recogniseDestination(path: string): Promise<T.KnownPlace>
  /** "This is the card": the destination is at this folder from now on and takes the mark of the
   *  card there, after an `other_card` refusal, a `twin` or a `copy`. Answers with the folders of its apps
   *  that stayed where they were, for the person to check. */
  moveDestinationHere(destinationId: number, path: string): Promise<string[]>
  /** "This is the card" in the report of an export to the place of a remembered destination: it
   *  takes the mark that this export wrote, whatever card is there now. */
  moveDestinationToExport(destinationId: number, operationId: number): Promise<void>
  /** Forgets a remembered destination. Nothing at its place changes, and Undo doesn't bring it
   *  back. */
  forgetDestination(destinationId: number): Promise<void>
  /** Takes back one backup of saves of an update: its copies leave the vault, to the computer's
   *  bin. Refused when a later backup came after it. */
  undoSaveBackup(backupId: number): Promise<void>
  /** Removes one copy of a save from the vault. Its file goes to the computer's bin. */
  removeSaveCopy(copyId: number): Promise<void>
  /** Whether the next updates of a destination back up save states too. */
  setSaveStates(destinationId: number, states: boolean): Promise<void>
  /** Adds the app of an export in Activity to the remembered destination at its place, such as
   *  RetroArch beside ES-DE. Refused as `other_card` when the card there carries another mark. */
  addDestinationApp(destinationId: number, operationId: number): Promise<void>
  /** Where the launcher keeps its games, pictures and lists. Empty when all lie together.
   *  `chosen` holds the folders that the person picked. Without it the launcher's settings
   *  answer. */
  exportFolders(
    targetId: string,
    path: string,
    chosen: T.LibraryFolders | null,
  ): Promise<T.ExportFolder[]>
  /** What is chosen, at once. Only the plan knows what is there already or can't go along. */
  exportTotal(request: T.ExportRequest): Promise<T.ExportTotal>
  /** Writes nothing. Call it again after every change of the request. */
  planExport(request: T.ExportRequest): Promise<T.ExportPlan>
  /** The update of a remembered destination with every app there, reviewed like any export once
   *  the changes there came back: call `planExport` with its request after every change.
   *  Refused when the card there isn't the one written last, as `other_card` when the person can
   *  say that it is. */
  planUpdate(destinationId: number): Promise<T.ExportPlan>
  plannedFiles(
    planId: string,
    state: T.PlannedFileState,
    offset: number,
    limit: number,
  ): Promise<{ total: number; rows: T.PlannedFile[] }>
  /** All games behind one warning, for leaving them out. */
  warningGames(planId: string, warningId: string): Promise<number[]>
  /** Checks everything again and answers before the first file. Refused when the plan no longer
   *  holds. */
  startExport(planId: string): Promise<T.Operation>

  // Copying, activity and reports
  /** Everything that ran or runs, newest first. */
  operations(): Promise<T.Operation[]>
  stopOperation(operationId: number): Promise<void>
  /** Checks location, access and space again before it goes on. Refused at once as
   *  `other_card` when an update's card has another mark. */
  continueOperation(operationId: number): Promise<T.Operation>
  discardPreview(operationId: number): Promise<T.DiscardPreview>
  discardOperation(operationId: number): Promise<void>
  report(operationId: number): Promise<T.Report>
  /** Writes a text file. `anonymous` leaves out names, paths and titles. */
  saveReport(operationId: number, path: string, anonymous: boolean): Promise<void>

  // Needs attention
  attention(includeIgnored: boolean): Promise<T.Attention>
  /** `accept` on a changed file takes it as it is now. */
  answerProblems(problemIds: string[], answer: T.Answer): Promise<void>
  /** Questions answered together are undone together. `gameId` is the game that the person picked
   *  for a picture without one. */
  answerQuestions(questionIds: number[], answer: T.Answer, gameId?: number): Promise<void>
  /** Answers what needs no person, as one change for `undoAnswers`. Returns how many it was. */
  settleQuestions(): Promise<number>
  /** What deleting the files of these questions about artwork without a game takes away. */
  artworkPreview(questionIds: number[]): Promise<T.RemovalPreview>
  /** Puts them into the computer's bin. Undo can't bring them back. */
  deleteArtwork(questionIds: number[]): Promise<void>
  undoAnswers(): Promise<void>
  /** Reads all files of the vault and reports `check` progress. `quick` compares only sizes
   *  and times. */
  checkFiles(quick: boolean): Promise<T.CheckResult>

  // Game database
  gameDatabase(): Promise<T.GameDatabase>
  /** Only after a yes. Reports `database` progress and continues an earlier download. */
  downloadGameDatabase(): Promise<void>
  useGameDatabaseFile(path: string): Promise<void>
  /** Every database in use, in the order of Settings. Asks no site. */
  databases(): Promise<T.Database[]>
  /** Asks the sites whether newer versions are out, only on request (D-105). Downloads nothing,
   *  and fails without a connection. */
  checkDatabases(): Promise<T.Database[]>
  /** Every database's id once, the first one wins where two differ. */
  setDatabaseOrder(ids: string[]): Promise<void>
  /** Games keep their titles, matches and details. */
  removeDatabase(id: string): Promise<void>
  /** The games that a changed database would match differently, until they are answered with
   *  `answerQuestions`: accept changes the match, reject keeps it. */
  databaseChanges(): Promise<T.DatabaseChange[]>
  /** The vaults that wait for their copies of the databases that earlier versions kept. */
  databasesWaiting(): Promise<T.WaitingVault[]>
  /** Such as for a vault that was deleted. */
  stopWaitingFor(id: string): Promise<void>
  /** A list, a zip with a pack of lists, or a support file. Reports `database-file` progress. */
  readDatabaseFile(path: string): Promise<T.DatabaseFile>
  /** Adds the file read last, with a system per console name; `null` leaves its lists out.
   *  `replaces` puts it in the place of an added database as its newer version. Every game is
   *  looked up in it before this returns the id of the database. */
  addDatabaseFile(systems: Record<string, string | null>, replaces: string | null): Promise<string>
  /** Counts what one database knows of the vault. Changes nothing. */
  databaseKnown(id: string): Promise<T.DatabaseKnown>
  forgetDatabaseFile(): Promise<void>
  /** Fills empty details of every game from the databases. `undoFill` takes the run back.
   *  Reports `details` progress. */
  fillDetails(): Promise<T.FilledDetails>
  /** Offers better details than those of the libraries in Needs attention. Changes no game. */
  findBetterDetails(): Promise<T.BetterDetails>
  /** Takes back one run of `fillDetails`; refused once anything else changed. */
  undoFill(change: number): Promise<void>
  /** The databases for this vault's consoles. No site is asked. */
  databaseSources(): Promise<T.DatabaseSource[]>
  /** Only after a yes. Reports `database-file` progress, continues an earlier download and
   *  reads it as `readDatabaseFile` reads a file. */
  downloadDatabase(source: string): Promise<T.DatabaseFile>
  /** The download page of a database whose site refuses apps. */
  openDatabasePage(source: string): Promise<void>

  // Find artwork and details
  /** What the games lack, and the sites that may be asked. Nothing is sent. */
  lookupSetup(gameIds: number[]): Promise<T.LookupSetup>
  onlineSources(): Promise<T.OnlineSource[]>
  /** The answer to what a site is sent. */
  answerOnlineSource(site: string, allow: boolean): Promise<void>
  /** Answers at once; `onLookup` tells how far it is. The lookup before can't be undone then. */
  startLookup(request: T.LookupRequest): Promise<T.LookupStatus>
  /** The last lookup, until the next one starts. */
  lookupStatus(): Promise<T.LookupStatus | null>
  stopLookup(): Promise<void>
  /** Goes on where it stopped, also after the app was closed. */
  continueLookup(): Promise<T.LookupStatus>
  lookupResults(): Promise<T.FoundGame[]>
  chooseFound(gameId: number, choice: T.FoundChoice): Promise<void>
  /** Takes back everything the last lookup brought. "Not the same" stays. */
  undoLookup(): Promise<void>
  /** Address of a picture found online that waits for an answer. */
  foundPictureUrl(questionId: number): string

  // Events
  onTaskProgress(handler: (progress: T.TaskProgress) => void): Promise<Stop>
  /** At most a few times a second while looking up, and when it ends. */
  onLookup(handler: (status: T.LookupStatus) => void): Promise<Stop>
  /** At most a few times a second while copying, and at every change of state. */
  onOperation(handler: (operation: T.Operation) => void): Promise<Stop>
  /** Games, files, tags or questions changed: load again what is shown. */
  onLibraryChanged(handler: () => void): Promise<Stop>
  /** The vault's drive went away or came back. */
  onVaultChanged(handler: (state: T.VaultState) => void): Promise<Stop>
  /** Files or folders dropped on the window. */
  onDrop(handler: (paths: string[]) => void): Promise<Stop>
  /** Asks before the window closes. `false` keeps it open. */
  onClose(mayClose: () => boolean | Promise<boolean>): Promise<Stop>
}

const on = <P>(name: string, handler: (payload: P) => void) =>
  listen<P>(name, (event) => handler(event.payload))

/** Everyone who may keep the window open. Tauri closes it as soon as one of its own listeners
 *  agrees, so a single listener asks them all. */
const closeGuards = new Set<() => boolean | Promise<boolean>>()
let closeListener: Promise<Stop> | undefined

const tauri: Api = {
  appInfo: () => invoke('app_info'),
  pickFolder: (title) => invoke('pick_folder', { title }),
  pickFile: (title, extensions) => invoke('pick_file', { title, extensions }),
  pickSaveFile: (title, name) => invoke('pick_save_file', { title, name }),
  showFile: (fileId) => invoke('show_file', { fileId }),
  showFolder: (path) => invoke('show_folder', { path }),
  openFile: (fileId) => invoke('open_file', { fileId }),
  credits: () => invoke('credits'),
  showLogs: () => invoke('show_logs'),
  checkNewVersion: () => invoke('check_new_version'),
  showNewVersion: () => invoke('show_new_version'),

  openLastVault: () => invoke('open_last_vault'),
  openVault: (path) => invoke('open_vault', { path }),
  createVault: (path) => invoke('create_vault', { path }),
  locateMovedVault: (path) => invoke('locate_moved_vault', { path }),
  recentVaults: () => invoke('recent_vaults'),
  restoreBackup: (vaultPath, backupId) => invoke('restore_backup', { vaultPath, backupId }),
  vaultStorage: () => invoke('vault_storage'),
  rebuildSearch: () => invoke('rebuild_search'),
  exportJson: (path) => invoke('export_json', { path }),

  librarySummary: () => invoke('library_summary'),
  allSystems: () => invoke('all_systems'),
  listGames: (query, offset, limit) => invoke('list_games', { query, offset, limit }),
  gameIds: (query) => invoke('game_ids', { query }),
  gameDetails: (gameId) => invoke('game_details', { gameId }),
  saveDetails: (gameId, changes) => invoke('save_details', { gameId, changes }),
  // Rust registers the `vault` protocol and serves `small-<file id>` and `full-<file id>`.
  pictureUrl: (fileId, size) => convertFileSrc(`${size}-${fileId}`, 'vault'),
  setMainMedia: (mediaId, kind) => invoke('set_main_media', { mediaId, kind }),
  addMedia: (gameId, kind, path) => invoke('add_media', { gameId, kind, path }),
  alternatives: (gameId, kind) => invoke('alternatives', { gameId, kind }),
  valueCounts: (gameId) => invoke('value_counts', { gameId }),
  chooseAlternative: (gameId, kind, pick) => invoke('choose_alternative', { gameId, kind, pick }),
  removeAlternative: (gameId, kind, pick) => invoke('remove_alternative', { gameId, kind, pick }),
  undoAlternative: (change) => invoke('undo_alternative', { change }),
  choiceOptions: (gameIds, kind) => invoke('choice_options', { gameIds, kind }),
  previewChoice: (gameIds, kind, among) => invoke('preview_choice', { gameIds, kind, among }),
  applyChoice: (gameIds, kind, among) => invoke('apply_choice', { gameIds, kind, among }),

  setFavorite: (gameIds, favorite) => invoke('set_favorite', { gameIds, favorite }),
  tagsOf: (gameIds) => invoke('tags_of', { gameIds }),
  changeTags: (gameIds, add, remove) => invoke('change_tags', { gameIds, add, remove }),
  renameTag: (tagId, name) => invoke('rename_tag', { tagId, name }),
  deleteTag: (tagId) => invoke('delete_tag', { tagId }),
  changeSystem: (gameIds, system) => invoke('change_system', { gameIds, system }),
  undoChange: () => invoke('undo_change'),
  undoChangesBack: (changeId) => invoke('undo_changes_back', { changeId }),
  removalPreview: (gameIds) => invoke('removal_preview', { gameIds }),
  removeGames: (gameIds) => invoke('remove_games', { gameIds }),
  undoSaveBackup: (backupId) => invoke('undo_save_backup', { backupId }),
  removeSaveCopy: (copyId) => invoke('remove_save_copy', { copyId }),
  setSaveStates: (destinationId, states) => invoke('set_save_states', { destinationId, states }),
  newGameList: (name, rule, gameIds) => invoke('new_game_list', { name, rule, gameIds }),
  renameGameList: (listId, name) => invoke('rename_game_list', { listId, name }),
  deleteGameList: (listId) => invoke('delete_game_list', { listId }),
  addToGameList: (listId, gameIds) => invoke('add_to_game_list', { listId, gameIds }),
  moveInGameList: (listId, gameId, to) => invoke('move_in_game_list', { listId, gameId, to }),
  removeFromGameList: (listId, gameIds) => invoke('remove_from_game_list', { listId, gameIds }),
  gameListGames: (listId, offset, limit) => invoke('game_list_games', { listId, offset, limit }),
  listOffers: () => invoke('list_offers'),
  acceptListOffer: (sourceId, name, listName) =>
    invoke('accept_list_offer', { sourceId, name, listName }),
  declineListOffer: (sourceId, name) => invoke('decline_list_offer', { sourceId, name }),

  systemFiles: (exportTarget) => invoke('system_files', { exportTarget }),
  systemFileDetails: (id, exportTarget) => invoke('system_file_details', { id, exportTarget }),
  systemFileGames: (id, exportTarget) => invoke('system_file_games', { id, exportTarget }),

  checkFile: (target, path, exportTarget) => invoke('check_file', { target, path, exportTarget }),
  findMissingFiles: (folder, exportTarget) =>
    invoke('find_missing_files', { folder, exportTarget }),
  acceptFiles: (matches, exportTarget) => invoke('accept_files', { matches, exportTarget }),

  scanSource: (request) => invoke('scan_source', { request }),
  cancelTask: (task) => invoke('cancel_task', { task }),
  skyscraperCache: () => invoke('skyscraper_cache'),
  planImport: (scanId, choices) => invoke('plan_import', { scanId, choices }),
  startImport: (scanId, choices) => invoke('start_import', { scanId, choices }),
  importGames: (scanId, groups) => invoke('import_games', { scanId, groups }),
  importMatches: (scanId, groups) => invoke('import_matches', { scanId, groups }),
  importQuestions: (scanId, choices) => invoke('import_questions', { scanId, choices }),
  // Rust serves `source-<scan id>-<picture id>` from the collection, read where it lies.
  sourcePictureUrl: (scanId, pictureId) =>
    convertFileSrc(`source-${encodeURIComponent(scanId)}-${pictureId}`, 'vault'),
  undoImportPreview: (operationId) => invoke('undo_import_preview', { operationId }),
  undoImport: (preview) => invoke('undo_import', { preview }),
  chooseArcadeList: (path) => invoke('choose_arcade_list', { path }),

  drives: () => invoke('drives'),
  inspectDestination: (path) => invoke('inspect_destination', { path }),
  exportTargets: () => invoke('export_targets'),
  rememberedDestinations: () => invoke('remembered_destinations'),
  destinationsWaiting: () => invoke('destinations_waiting'),
  rememberDestination: (operationId, name) => invoke('remember_destination', { operationId, name }),
  recogniseDestination: (path) => invoke('recognise_destination', { path }),
  moveDestinationHere: (destinationId, path) =>
    invoke('move_destination_here', { destinationId, path }),
  moveDestinationToExport: (destinationId, operationId) =>
    invoke('move_destination_to_export', { destinationId, operationId }),
  forgetDestination: (destinationId) => invoke('forget_destination', { destinationId }),
  addDestinationApp: (destinationId, operationId) =>
    invoke('add_destination_app', { destinationId, operationId }),
  exportFolders: (targetId, path, chosen) => invoke('export_folders', { targetId, path, chosen }),
  exportTotal: (request) => invoke('export_total', { request }),
  planExport: (request) => invoke('plan_export', { request }),
  planUpdate: (destinationId) => invoke('plan_update', { destinationId }),
  plannedFiles: (planId, state, offset, limit) =>
    invoke('planned_files', { planId, state, offset, limit }),
  warningGames: (planId, warningId) => invoke('warning_games', { planId, warningId }),
  startExport: (planId) => invoke('start_export', { planId }),

  operations: () => invoke('operations'),
  stopOperation: (operationId) => invoke('stop_operation', { operationId }),
  continueOperation: (operationId) => invoke('continue_operation', { operationId }),
  discardPreview: (operationId) => invoke('discard_preview', { operationId }),
  discardOperation: (operationId) => invoke('discard_operation', { operationId }),
  report: (operationId) => invoke('report', { operationId }),
  saveReport: (operationId, path, anonymous) =>
    invoke('save_report', { operationId, path, anonymous }),

  attention: (includeIgnored) => invoke('attention', { includeIgnored }),
  answerProblems: (problemIds, answer) => invoke('answer_problems', { problemIds, answer }),
  settleQuestions: () => invoke('settle_questions'),
  artworkPreview: (questionIds) => invoke('artwork_preview', { questionIds }),
  deleteArtwork: (questionIds) => invoke('delete_artwork', { questionIds }),
  answerQuestions: (questionIds, answer, gameId) =>
    invoke('answer_questions', { questionIds, answer, gameId }),
  undoAnswers: () => invoke('undo_answers'),
  checkFiles: (quick) => invoke('check_files', { quick }),

  gameDatabase: () => invoke('game_database'),
  downloadGameDatabase: () => invoke('download_game_database'),
  useGameDatabaseFile: (path) => invoke('use_game_database_file', { path }),
  databases: () => invoke('databases'),
  checkDatabases: () => invoke('check_databases'),
  setDatabaseOrder: (ids) => invoke('set_database_order', { ids }),
  removeDatabase: (id) => invoke('remove_database', { id }),
  databaseChanges: () => invoke('database_changes'),
  databasesWaiting: () => invoke('databases_waiting'),
  stopWaitingFor: (id) => invoke('stop_waiting_for', { id }),
  readDatabaseFile: (path) => invoke('read_database_file', { path }),
  addDatabaseFile: (systems, replaces) => invoke('add_database_file', { systems, replaces }),
  databaseKnown: (id) => invoke('database_known', { id }),
  forgetDatabaseFile: () => invoke('forget_database_file'),
  fillDetails: () => invoke('fill_details'),
  findBetterDetails: () => invoke('find_better_details'),
  undoFill: (change) => invoke('undo_fill', { change }),
  databaseSources: () => invoke('database_sources'),
  downloadDatabase: (source) => invoke('download_database', { source }),
  openDatabasePage: (source) => invoke('open_database_page', { source }),

  lookupSetup: (gameIds) => invoke('lookup_setup', { gameIds }),
  onlineSources: () => invoke('online_sources'),
  answerOnlineSource: (site, allow) => invoke('answer_online_source', { site, allow }),
  startLookup: (request) => invoke('start_lookup', { request }),
  lookupStatus: () => invoke('lookup_status'),
  stopLookup: () => invoke('stop_lookup'),
  continueLookup: () => invoke('continue_lookup'),
  lookupResults: () => invoke('lookup_results'),
  chooseFound: (gameId, choice) => invoke('choose_found', { gameId, choice }),
  undoLookup: () => invoke('undo_lookup'),
  foundPictureUrl: (questionId) => convertFileSrc(`found-${questionId}`, 'vault'),

  onTaskProgress: (handler) => on('task-progress', handler),
  onLookup: (handler) => on('lookup', handler),
  onOperation: (handler) => on('operation', handler),
  onLibraryChanged: (handler) => on('library-changed', handler),
  onVaultChanged: (handler) => on('vault-changed', handler),
  onDrop: (handler) =>
    getCurrentWebview().onDragDropEvent((event) => {
      if (event.payload.type === 'drop') handler(event.payload.paths)
    }),
  onClose: async (mayClose) => {
    closeGuards.add(mayClose)
    closeListener ??= getCurrentWindow().onCloseRequested(async (event) => {
      for (const guard of closeGuards) if (!(await guard())) return event.preventDefault()
    })
    await closeListener
    return () => void closeGuards.delete(mayClose)
  },
}

/** The implementation in use. */
export let api: Api = tauri

/** Replaces the engine. Only the browser preview and tests call this. */
export function useApi(other: Api) {
  api = other
}
