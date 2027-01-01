// The words of Find artwork and details, its entries elsewhere and Settings › Online sources.

import { count } from '../../lib/format'
import { text } from '../../lib/text'
import type { FindKind, LookupStatus, Verdict } from '../../lib/types'

export const kindName = (kind: FindKind) => (kind === 'details' ? 'Details' : text.media[kind])

/** Where the person started, as the screens say it. */
export function scopeText(scope: string, games: number): string {
  if (scope === 'one') return 'One game · from Game details'
  const kind = scope.startsWith('filter:') ? scope.slice(7) : ''
  if (kind)
    return `${count(games, 'game')} · filter: missing ${kindName(kind as FindKind).toLowerCase()}`
  return `${count(games, 'game')} ticked`
}

export const find = {
  title: 'Find artwork and details',
  steps: ['Look for', 'Looking up', 'Results'],
  fromDetails: 'Find artwork and details',
  fromTicked: 'Find artwork',
  fromTickedText: 'Look up missing pictures and details of the ticked games.',
  fromFilter: (kind: FindKind, games: number) =>
    `Find ${kindName(kind).toLowerCase()} online · ${count(games, 'game')}`,
  header: {
    running: 'Looking up',
    waiting: 'Lookup waiting',
    stopped: 'Lookup stopped',
    closed: 'Lookup stopped',
  } as Partial<Record<LookupStatus['state'], string>>,

  // Look for
  what: 'What should be looked up?',
  games: (n: number) => `Games · ${n}`,
  missing: (kinds: string[]) => (kinds.length ? `Missing: ${kinds.join(', ')}` : 'Nothing missing'),
  more: (n: number) => `and ${count(n, 'more game')}`,
  lookFor: 'Look for',
  ofMissing: (n: number, of: number) => `${n} of ${of} missing`,
  lookForText:
    'What is missing is filled in for games found by checksum. Where you already have a cover, a different one found by checksum comes beside yours, and yours stays the main one.',
  sites: 'Where, in this order',
  thumbnailsGive: 'Covers, screenshots, title screens and logos · No account',
  databasesName: 'Game databases',
  databasesGive:
    'Empty details: genre, year, players, developer, publisher, series · On this computer',
  allowed: 'Allowed',
  asksFirst: 'Asks first',
  notAllowed: 'Not allowed',
  ready: 'Ready',
  noDatabase: 'No database',
  notAllowedText: 'You chose Not now. Allow it in Settings › Online sources.',
  openSettings: 'Open Settings',
  noDatabaseTitle: 'Details need a game database',
  noDatabaseText: 'Add one in Settings › Game databases. Pictures can still be found.',
  whatIsSent: 'What is sent?',
  whatIsSentLabel: (site: string) => `What ${site} is sent`,
  keptTitle: 'Your edits and choices stay',
  keptText:
    'A site never replaces a title, detail or picture you edited or chose, unless you choose the new one. Nothing is sent before you allow a site.',
  replacesTitle: 'This replaces the unfinished lookup',
  replacesText:
    'Its games that weren’t asked yet leave the queue, and it can no longer be undone. What it brought stays.',
  start: 'Start looking up',

  // The question before a site's first use
  consentTitle: (site: string) => `Allow ${site}?`,
  consentText: (site: string) =>
    `${site} is asked only when you choose Find artwork and details. This is everything it gets.`,
  sent: 'Sent on lookup',
  sends: {
    'game-names': 'The name of each game, as the game database or its file names it',
    consoles: 'The console of each game',
    app: 'The app’s own name and version',
  } as Record<string, string>,
  example: 'The exact request for one game',
  neverSent: 'Never sent',
  neverSentText:
    'Paths, folders, your user name, the computer’s name, checksums and the files themselves.',
  licence: 'Licence',
  notNow: 'Not now',
  allow: 'Allow',
  close: 'Close',

  // Looking up
  looking: (n: number) => `Looking up ${count(n, 'game')}`,
  stopped: 'Lookup stopped',
  closed: 'Stopped when the app closed',
  waitingFor: (site: string) => `Waiting for ${site}`,
  queues: 'Each site has its own queue, saved in the vault.',
  progress: 'How far the lookup is',
  soFar: (status: LookupStatus) =>
    `So far: ${status.sameFile} same file · ${status.toCheck} to check · ${status.nothing} not found`,
  asked: (asked: number, total: number) => `${asked} of ${total} asked`,
  waitTitle: (site: string) => `${site} asked to wait`,
  waitText: (until: string) =>
    `Its answer says to ask again at ${until}. The rest waits in its queue and continues by itself then. If the app is closed then, it continues when you open it and choose Continue.`,
  recognisingTitle: 'Your games are still being recognised',
  recognisingText: 'The lookup starts by itself after that, so that no game misses its details.',
  noDailyLimit: 'No site that the app asks now has a daily limit.',
  closedTitle: 'Continues where it stopped',
  closedText: (asked: number, total: number) =>
    `The app closed after ${asked} of ${total} games. What was filled in stayed in the vault.`,
  stoppedTitle: 'The queue is saved',
  stoppedText:
    'It continues where it stopped, also after you close the app. What was filled in stays, and the results can undo it.',
  errorTitle: 'The lookup stopped by itself',
  seeResults: 'See results so far',
  stop: 'Stop',
  continue: 'Continue',

  // Results
  lookedUp: (n: number) => `${count(n, 'game')} looked up`,
  resultsText:
    'Found by checksum fills only what was empty. Found by name waits for your answer. Nothing you edited or chose was replaced.',
  undo: 'Undo this lookup',
  undoneTitle: 'Lookup undone',
  undoneText:
    'Everything it filled in or added left the vault again. Your answers “Not the same” stay remembered.',
  again: 'Look up again',
  done: 'Done',
  stillTitle: (status: LookupStatus) =>
    status.state === 'waiting'
      ? 'Waiting for a site'
      : status.state === 'running'
        ? 'Still looking up'
        : 'Lookup stopped',
  stillText: (n: number) =>
    `${count(n, 'game')} not asked yet. The results grow as the queue goes on.`,
  showProgress: 'Show progress',
  show: 'Show',
  tabs: ['All', 'Same file', 'Known', 'Can’t tell', 'Nothing found', 'Not asked yet'],
  verdicts: {
    same_file: 'Same file',
    known: 'Known to the game databases',
    same_name: 'Can’t tell · same full name',
    title_only: 'Can’t tell · only the title matches',
    nothing: 'Nothing found',
    queued: 'Not asked yet',
  } satisfies Record<Verdict, string>,
  sameFileWhy:
    'The game database knows this file by its checksum, and what was found has its full name. Missing pictures and empty details were filled in.',
  knownWhy:
    'The game databases know this game by its serial, its set name or your earlier answer, not by its checksum. Empty details were filled in where a database has them.',
  sameNameWhy: (site: string) =>
    `${site} has a picture with this game’s whole name, but nothing says it is this file. Nothing of it is in your vault before you answer.`,
  titleOnlyWhy: (site: string) =>
    `Only the title matches at ${site}. Nothing of it is in your vault before you answer.`,
  nothingWhy:
    'Nothing was found. A miss is remembered, so the next lookup doesn’t ask again for a while.',
  queuedWhy: 'It waits in the queue of each site.',
  yesTitle: 'Same game · your answer',
  yesText: 'Its missing pictures came in.',
  noTitle: 'Not the same',
  noText: 'Nothing of it came in, and it isn’t suggested again. Its pictures left the cache.',
  acceptAll: (n: number, system: string) => `Accept all ${n} on ${system}`,
  sameGame: 'Same game',
  notSame: 'Not the same',
  keys: 'Keys: 1 Same game · 2 Not the same · ↑ ↓ another game',
  yours: 'Yours',
  found: 'Found',
  file: 'File',
  console: 'Console',
  details: 'Details',
  pictures: 'Pictures',
  credits: 'What each site gave',
  empty: 'Empty',
  editedByYou: 'Edited by you',
  filledIn: 'Filled in',
  leftEmpty: 'Left empty',
  fillIn: 'Fill in',
  keepEdit: 'Keep my edit',
  keepMine: 'Keep mine',
  takeNew: 'Take the new one',
  ownEdit: 'Your own edit. It changes only if you choose the new one.',
  wasMissing: (site: string) => `Was missing · ${site}`,
  addedAsMain: 'Added as main',
  addedBeside: 'Added beside',
  leftOut: 'Left out',
  waits: 'Waits in the cache',
  add: 'Add',
  another: (kind: string) => `${kind} · a different one`,
  leave: 'Leave it',
  beside: 'Add beside',
  main: 'Use as main',
  besideText: (chosen: boolean) =>
    `${chosen ? 'You chose your cover. It stays main unless you choose Use as main.' : 'Add beside keeps yours as main.'} Use as main keeps yours as another cover.`,
  yourMain: 'Your main picture',
  foundAt: (site: string) => `Found at ${site}`,
  previous: 'Previous game',
  next: 'Next game',
  position: (at: number, of: number) => `${at} of ${of}`,
  game: 'Game',
  noGames: 'No games here.',
  licenceOf: (licence: string) => `Licence: ${licence}`,
  summary: (game: { verdict: Verdict; answer: string | null; filled: number; compare: number }) =>
    [
      game.answer === 'no'
        ? 'Not the same'
        : game.answer === 'yes'
          ? 'Same game'
          : find.verdicts[game.verdict],
      game.filled ? `${game.filled} filled in` : '',
      game.compare ? `${game.compare} to compare` : '',
    ]
      .filter(Boolean)
      .join(' · '),
  open: (n: number) => (n ? `${count(n, 'question')} open` : 'All answered'),
  openText: (n: number) =>
    n ? 'They wait in Needs attention too.' : 'Undo stays possible until the next lookup.',
  answered: (title: string, answer: string) => `${title}: ${answer}`,

  // Settings
  onlineSources: 'Online sources',
  onlineSourcesText: 'Choose which sites Find artwork can use.',
  onlyOnLookup: 'Sites are contacted only when you start a lookup.',
  askFirst: 'Ask first',
  allowOpen: 'Allow…',
  stopAllowing: 'Stop allowing',
  stopAllowingLabel: (site: string) => `Stop allowing ${site}`,
  allowLabel: (site: string) => `Allow ${site}`,
}
