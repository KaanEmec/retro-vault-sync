<script lang="ts">
  import { api } from '../../lib/api'
  import { dateTime } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { Backup, VaultState } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Row from '../../parts/Row.svelte'
  import RestoreBackup from './RestoreBackup.svelte'

  /** The safe things to do about a vault that doesn't open. */
  interface Props {
    vault: Exclude<VaultState, { state: 'none' | 'open' }>
    busy: boolean
    run: (work: () => Promise<VaultState | null>) => Promise<void>
    pick: (title: string, then: (path: string) => Promise<VaultState>) => Promise<VaultState | null>
  }
  let { vault, busy, run, pick }: Props = $props()

  let restoring = $state.raw<Backup | null>(null)
  /** The state that a retry met again. */
  let still = $state<VaultState['state'] | null>(null)

  async function retry() {
    const { path, state } = vault
    still = null
    await run(() => api.openVault(path))
    still = state
  }
</script>

{#if vault.state === 'drive_offline' || vault.state === 'already_open'}
  <div class="line">
    <Button kind="primary" icon="refresh" disabled={busy} onclick={retry}>
      {text.start.retry}
    </Button>
    <span role="status">
      {#if still === vault.state}
        {still === 'drive_offline' ? text.start.offlineStill : text.start.inUseStill}
      {/if}
    </span>
  </div>
{:else if vault.state === 'folder_moved'}
  <Row
    icon="folder"
    title={text.start.locate}
    text={text.start.locateText}
    disabled={busy}
    onclick={() => run(() => pick(text.start.locate, api.locateMovedVault))}
  />
{:else if vault.state === 'catalog_damaged'}
  {#if vault.backups.length}
    <section class="part">
      <h3 class="kicker">{text.start.backups}</h3>
      {#each vault.backups as backup (backup.id)}
        <Row
          icon="undo"
          title={dateTime(backup.madeAt)}
          text={text.start.backup(backup.games, backup.laterChanges)}
          disabled={busy}
          onclick={() => (restoring = backup)}
        />
      {/each}
    </section>
  {:else}
    <Row
      icon="folder"
      title={text.start.fullBackup}
      text={text.start.fullBackupText}
      disabled={busy}
      onclick={() => run(() => pick(text.start.fullBackup, api.openVault))}
    />
  {/if}
{/if}
{#if restoring}
  <RestoreBackup vaultPath={vault.path} backup={restoring} onclose={() => (restoring = null)} />
{/if}

<style>
  .line {
    margin-bottom: 14px;
  }
</style>
