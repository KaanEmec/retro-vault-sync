// The rules of an import by kind: names, order and how they are sent.

import type { IconName } from '../../lib/icons'
import { text } from '../../lib/text'
import type { Field, ImportChoices, ImportKind, KindRule, MediaType } from '../../lib/types'

export const isMedia = (kind: ImportKind): kind is MediaType => kind in text.media
export const kindName = (kind: ImportKind): string =>
  isMedia(kind) ? text.media[kind] : text.fields[kind]

/** From left to right. `beside` is only for media. */
export const positions: KindRule[] = ['skip', 'fill', 'beside', 'overwrite', 'ask']

/** How often a game was played only goes up, so no rule is offered for it. */
const counters: ImportKind[] = ['play_count', 'play_time', 'last_played']
/** Every kind, also those that the chosen games don't have: a game that is chosen later can. */
export const allKinds = (Object.keys({ ...text.media, ...text.fields }) as ImportKind[]).filter(
  (kind) => !counters.includes(kind),
)

export type Rules = Record<ImportKind, KindRule>
export type RuleChoices = Pick<ImportChoices, 'rule' | 'kinds' | 'includeVideos'>

export const allWith = (rule: KindRule) =>
  Object.fromEntries(allKinds.map((kind) => [kind, rule])) as Rules
/** Skips everything but the videos that are missing. */
export const videosOnly = (): Rules => ({ ...allWith('skip'), video: 'fill' })

/** The rule that all of these kinds share. */
export function common(kinds: ImportKind[], rule: (kind: ImportKind) => KindRule): KindRule | null {
  const rules = new Set(kinds.map(rule))
  return rules.size === 1 ? [...rules][0]! : null
}

/** One rule for everything stays one, also without the videos, so that the switch for videos and
 *  the row Video always say the same. */
export function toChoices(rules: Rules): RuleChoices {
  const { video } = rules
  const rest = common(
    allKinds.filter((kind) => kind !== 'video'),
    (kind) => rules[kind],
  )
  const isOne = rest === 'fill' || rest === 'overwrite' || rest === 'ask'
  return isOne && (video === rest || video === 'skip')
    ? { rule: rest, kinds: {}, includeVideos: video !== 'skip' }
    : { rule: 'per_kind', kinds: rules, includeVideos: true }
}

/** "Fill gaps only", or "Only video" when one or two kinds come. */
export function ruleName(choices: ImportChoices, kinds: ImportKind[]): string {
  if (choices.rule !== 'per_kind') return text.import.rules[choices.rule]
  const taken = kinds.filter((kind) => (choices.kinds[kind] ?? 'fill') !== 'skip')
  if (!taken.length) return text.import.noKinds
  return taken.length < 3
    ? text.import.onlyKinds(...taken.map((kind) => kindName(kind).toLowerCase()))
    : text.import.rules.per_kind
}

const icons: Partial<Record<ImportKind, IconName>> = {
  cover: 'cover',
  back_cover: 'cover',
  box_3d: 'cart',
  physical_media: 'cart',
  logo: 'gem',
  marquee: 'gem',
  map: 'planet',
  video: 'video',
  manual: 'manual',
  title: 'edit',
  sort_title: 'edit',
  alt_titles: 'edit',
  genre: 'tag',
  series: 'list',
  players: 'ball',
  release_date: 'clock',
  rating: 'star',
  age_rating: 'shield',
  developer: 'chip',
  publisher: 'stack',
  region: 'planet',
  language: 'planet',
  favorite: 'star',
  completed: 'check',
  emulator: 'settings',
  core: 'settings',
}
export const kindIcon = (kind: MediaType | Field): IconName =>
  icons[kind] ?? (isMedia(kind) ? 'image' : 'doc')
