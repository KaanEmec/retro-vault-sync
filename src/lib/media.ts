// The names and icons of media.

import type { IconName } from './icons'
import { usesDiscs } from './systems'
import { text } from './text'
import type { MediaType } from './types'

/** The five kinds that every game shows, also when they are missing, always in this order. */
export const markedMedia = ['cover', 'physical_media', 'screenshot', 'video', 'manual'] as const

export function mediaName(kind: MediaType, system: string): string {
  if (kind !== 'physical_media') return text.media[kind]
  return usesDiscs(system) ? text.vault.discArt : text.vault.cartArt
}

export function mediaIcon(kind: MediaType, system: string): IconName {
  if (kind === 'physical_media') return usesDiscs(system) ? 'disc' : 'cart'
  if (kind === 'cover' || kind === 'video' || kind === 'manual') return kind
  return 'image'
}
