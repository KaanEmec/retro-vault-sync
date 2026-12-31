<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import type { BackedUp, SavesBackup } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Tick from '../../parts/Tick.svelte'

  /** What the backup at the start of an update review brought (D-113). */
  let { destination, saves }: { destination: string; saves: SavesBackup } = $props()
  const t = text.saves
  let undone = $state(false)
  /** The person's answer in this review, until the next one shows it. */
  let chosen = $state<boolean | null>(null)
  const states = $derived(chosen ?? saves.states)

  /** A first backup can bring thousands. Game details has them all. */
  const SHOWN = 50

  const summary = $derived(
    saves.copies.length
      ? t.copied(saves.copies.length)
      : saves.unreadable.length || saves.missingBytes
        ? t.noneCopied
        : saves.found
          ? t.noneNew(saves.found)
          : t.none,
  )

  function line(copy: BackedUp): string {
    const kind = copy.kind === 'state' ? ` (${t.state})` : copy.title ? '' : ` (${t.card})`
    return t.copy(copy.title, copy.name) + kind
  }

  async function undo(backup: number) {
    try {
      await api.undoSaveBackup(backup)
      undone = true
    } catch (error) {
      app.fail(error)
    }
  }

  async function tick(on: boolean) {
    try {
      await api.setSaveStates(saves.destinationId, on)
      chosen = on
    } catch (error) {
      app.fail(error)
    }
  }
</script>

{#snippet more(all: unknown[])}
  {#if all.length > SHOWN}<p><small>{t.more(all.length - SHOWN)}</small></p>{/if}
{/snippet}

<section class="part" aria-label={t.backedUp(destination)}>
  <div class="kicker">{t.backedUp(destination)}</div>
  {#if undone}
    <p role="status">{t.undone}</p>
  {:else}
    <p>{summary}</p>
    {#if saves.copies.length}
      <ul>
        {#each saves.copies.slice(0, SHOWN) as copy (copy.id)}<li>{line(copy)}</li>{/each}
      </ul>
      {@render more(saves.copies)}
    {/if}
    {#each saves.asked.slice(0, SHOWN) as copy (copy.id)}
      <p class="warn">{t.asked(copy.title ?? copy.name)}</p>
    {/each}
    {@render more(saves.asked)}
  {/if}
  {#each saves.renamed.slice(0, SHOWN) as renamed (renamed.gameId)}
    <p class="warn">{t.renamed(renamed.title, renamed.save)}</p>
  {/each}
  {@render more(saves.renamed)}
  {#if saves.missingBytes}<p class="bad">{t.noRoom(saves.missingBytes)}</p>{/if}
  {#each saves.unreadable.slice(0, SHOWN) as file (file)}
    <p class="bad">{t.unreadable(file)}</p>
  {/each}
  {@render more(saves.unreadable)}
  {#each saves.links as link (link)}
    <p class="warn">{t.link(link)}</p>
  {/each}
  {#each saves.leftOut as folder (folder)}
    <p><small>{t.leftOut(folder)}</small></p>
  {/each}
  {#if saves.statesLeft}<p><small>{t.statesLeft(saves.statesLeft)}</small></p>{/if}
  <p><small>{t.neverWritten}</small></p>
  <Tick label={t.states} checked={states} ontick={(on) => tick(on)} />
  <p><small>{t.statesText}</small></p>
  {#if saves.backupId !== null && !undone}
    <Button kind="link" onclick={() => undo(saves.backupId!)}>{t.undo}</Button>
  {/if}
</section>

<style>
  ul {
    margin: 0;
    padding-left: 18px;
  }
  .warn {
    color: var(--warn);
  }
  .bad {
    color: var(--bad);
  }
</style>
