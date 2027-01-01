<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { bytes, dateTime } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { Backup, Vault, VaultStorage } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Backups from '../start/Backups.svelte'
  import RestoreBackup from '../start/RestoreBackup.svelte'
  import Band from './Band.svelte'
  import Line from './Line.svelte'

  /** Settings › Vault: where it is, what it takes, and its backups. `storage` is `null` until it
   *  is measured and `undefined` when that failed. */
  let { vault, storage }: { vault: Vault; storage: VaultStorage | null | undefined } = $props()

  const words = text.settings
  let dialog = $state<'backups' | 'move' | null>(null)
  let restoring = $state.raw<Backup | null>(null)

  const latest = $derived(storage?.backups.find((backup) => !backup.beforeRestore))
  const parts = $derived(
    storage
      ? [
          { name: words.games, bytes: storage.gameBytes, colour: '#74efd2' },
          { name: words.media, bytes: storage.mediaBytes, colour: '#9eaaff' },
          {
            name: words.other,
            bytes: storage.bytes - storage.gameBytes - storage.mediaBytes,
            colour: '#ffb279',
          },
        ]
      : [],
  )
  const close = () => (dialog = null)
</script>

<div class="heading">
  <h3 tabindex="-1">{words.vault}</h3>
  <Button icon="folder" onclick={() => app.go({ name: 'start' })}>{words.openOther}</Button>
</div>

<Band>
  <div class="place">
    <span class="drive"><Icon name="drive" size={26} /></span>
    <div class="name">
      <h4>{vault.name}</h4>
      <small>{vault.path}</small>
    </div>
    <Button icon="folder" onclick={() => api.showFolder(vault.path).catch((e) => app.fail(e))}>
      {words.showFolder}
    </Button>
  </div>
  <div class="space">
    {#if storage}
      <span><b>{bytes(storage.bytes)}</b> {words.used}</span>
      <span><b>{bytes(storage.freeBytes)}</b> {words.free}</span>
    {:else}
      <span role="status">{storage === null ? words.measuring : words.notMeasured}</span>
    {/if}
  </div>
  <!-- The bar is the vault and the free space, without whatever else is on the drive. -->
  <div class="meter" aria-hidden="true">
    {#if storage}
      {#each parts as part (part.name)}
        {#if part.bytes > 0}
          <i
            style:background={part.colour}
            style:width="{(part.bytes / (storage.bytes + storage.freeBytes)) * 100}%"
          ></i>
        {/if}
      {/each}
    {/if}
  </div>
  <ul>
    {#each parts as part (part.name)}
      <li style:--colour={part.colour}>{part.name} · {bytes(part.bytes)}</li>
    {/each}
  </ul>
</Band>

<section>
  <h4>{words.backups}</h4>
  <Line
    icon="clock"
    tone="mint"
    title={words.catalogBackups}
    text={storage ? words.lastBackup(latest ? dateTime(latest.madeAt) : null) : undefined}
  >
    {#snippet action()}
      <Button icon="undo" disabled={!storage?.backups.length} onclick={() => (dialog = 'backups')}>
        {words.viewBackups}
      </Button>
    {/snippet}
  </Line>
  <Line icon="drive" tone="blue" title={words.move} text={words.moveText}>
    {#snippet action()}
      <Button icon="next" onclick={() => (dialog = 'move')}>{words.viewSteps}</Button>
    {/snippet}
  </Line>
</section>
<p class="hint"><Icon name="shield" size={17} />{words.backupsText}</p>

{#if restoring}
  <RestoreBackup vaultPath={vault.path} backup={restoring} onclose={() => (restoring = null)} />
{:else if dialog === 'backups' && storage}
  <Dialog title={words.catalogBackups} onclose={close}>
    <p>{words.chooseBackup}</p>
    <Backups
      backups={storage.backups}
      onchoose={(backup) => {
        close()
        restoring = backup
      }}
    />
  </Dialog>
{:else if dialog === 'move'}
  <Dialog title={words.move} onclose={close}>
    <ol>
      {#each words.moveSteps(vault.path) as step (step)}<li>{step}</li>{/each}
    </ol>
  </Dialog>
{/if}

<style>
  .place {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 16px;
  }
  .drive {
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    border: 1px solid #ffffff20;
    border-radius: 9px;
    color: var(--accent);
    background: #ffffff10;
  }
  .name {
    flex: 1 1 150px;
  }
  .name h4 {
    font-size: 19px;
    font-weight: 640;
  }
  .name small {
    display: block;
    margin-top: 3px;
    font-size: 12.5px;
    user-select: text;
  }
  .space {
    display: flex;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 4px 14px;
    margin-top: 23px;
    color: #bbcedf;
  }
  .space b {
    color: var(--text);
  }
  .meter {
    display: flex;
    gap: 3px;
    height: 9px;
    margin: 13px 0 11px;
    overflow: hidden;
    border-radius: 4px;
    background: #4a5d74;
  }
  .meter i {
    min-width: 3px;
  }
  ul {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 16px;
    min-height: 17px;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: 12px;
    color: #dbe7f6;
  }
  li {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  ul li::before {
    content: '';
    width: 8px;
    height: 8px;
    border-radius: 2px;
    background: var(--colour);
  }
  ol {
    margin: 0;
    padding-left: 20px;
  }
  ol li {
    display: list-item;
    padding-block: 5px;
  }
</style>
