<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { dateTime } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { Backup } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import { checkFiles } from '../../parts/check.svelte'
  import Dialog from '../../parts/Dialog.svelte'

  /** Asks before a backup replaces the catalog, and says what gets lost. */
  let { vaultPath, backup, onclose }: { vaultPath: string; backup: Backup; onclose: () => void } =
    $props()
  let busy = $state(false)

  async function restore() {
    busy = true
    try {
      const restored = await api.restoreBackup(vaultPath, backup.id)
      // The older catalog knows nothing of what could be undone in this one.
      app.opened = {}
      await app.setVault(restored)
      // Files may have come and gone since the backup.
      void checkFiles(true)
    } catch (error) {
      app.fail(error)
    }
    onclose()
  }
</script>

<Dialog title={text.start.restore} {onclose}>
  <p>{text.start.restoreText(dateTime(backup.madeAt))}</p>
  <p><strong>{text.start.restoreLoss(backup.later)}</strong></p>
  {#if backup.later}<p>{text.start.restoreUndo}</p>{/if}
  <p>{text.start.restoreFiles}</p>
  {#snippet actions()}
    <Button kind="plain" onclick={onclose}>{text.common.cancel}</Button>
    <Button kind="primary" icon="undo" disabled={busy} onclick={restore}>
      {text.start.restoreNow}
    </Button>
  {/snippet}
</Dialog>
