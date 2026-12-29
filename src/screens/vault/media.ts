// The five kinds of media that every game shows as marks, always in this order.

import type { IconName } from '../../lib/icons'
import { usesDiscs } from '../../lib/systems'
import { text } from '../../lib/text'
import type { MediaType } from '../../lib/types'

export const markedMedia = ['cover', 'physical_media', 'screenshot', 'video', 'manual'] as const
type Marked = (typeof markedMedia)[number]

const icons: Record<Exclude<Marked, 'physical_media'>, IconName> = {
  cover: 'cover',
  screenshot: 'image',
  video: 'video',
  manual: 'manual',
}

export function mark(
  kind: Marked,
  system: string,
): { kind: MediaType; icon: IconName; name: string } {
  if (kind !== 'physical_media') return { kind, icon: icons[kind], name: text.media[kind] }
  const disc = usesDiscs(system)
  return {
    kind,
    icon: disc ? 'disc' : 'cart',
    name: disc ? text.vault.discArt : text.vault.cartArt,
  }
}
