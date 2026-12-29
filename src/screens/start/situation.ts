import type { IconName } from '../../lib/icons'
import { text } from '../../lib/text'
import type { VaultState } from '../../lib/types'

/** How a state of the vault introduces itself. */
export function situation(vault: VaultState): { icon: IconName; title: string; text: string } {
  const { start } = text
  switch (vault.state) {
    case 'none':
    case 'open':
      return { icon: 'stack', title: start.title, text: start.text }
    case 'drive_offline':
      return { icon: 'drive', title: start.offline, text: start.offlineText(vault.volume) }
    case 'folder_moved':
      return { icon: 'folder', title: start.moved, text: start.movedText(vault.name) }
    case 'catalog_damaged':
      return vault.backups.length
        ? { icon: 'warn', title: start.damaged, text: start.damagedText(vault.name) }
        : { icon: 'warn', title: start.noBackup, text: start.noBackupText(vault.name) }
    case 'newer_vault':
      return { icon: 'shield', title: start.newer, text: start.newerText(vault.name, vault.schema) }
    case 'already_open':
      return { icon: 'stack', title: start.inUse, text: start.inUseText(vault.name) }
  }
}
