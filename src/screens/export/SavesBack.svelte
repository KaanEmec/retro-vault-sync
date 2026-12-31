<script lang="ts">
  import { text } from '../../lib/text'
  import type { BackedUp, SavesBackup } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Tick from '../../parts/Tick.svelte'

  /** What the backup at the start of an update review brought (D-113). */
  let {
    destination,
    saves,
    undone,
    onundo,
    onstates,
  }: {
    destination: string
    saves: SavesBackup
    undone: boolean
    onundo: () => void
    onstates: (on: boolean) => void
  } = $props()
  const t = text.saves

  /** A first backup can bring thousands. Game details has them all. */
  const SHOWN = 50

  const summary = $derived(
    saves.copies.length
      ? t.copied(saves.copies.length)
      : saves.unreadable.length || saves.missingBytes
        ? t.noneCopied
        : saves.found
          ? saves.inVault < saves.found
            ? t.nothingNew
            : t.noneNew(saves.found)
          : saves.noPlace
            ? t.noPlace
            : t.none,
  )

  function line(copy: BackedUp): string {
    const kind = copy.kind === 'state' ? ` (${t.state})` : copy.title ? '' : ` (${t.card})`
    return t.copy(copy.title, copy.name) + kind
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
  {#if saves.inVault < saves.found && !undone}
    <p class="warn">{t.notInVault(saves.found - saves.inVault, saves.found)}</p>
  {/if}
  {#if saves.keys.length}<p><small>{t.keys(saves.keys.join(', '))}</small></p>{/if}
  {#each saves.links as link (link)}
    <p class="warn">{t.link(link)}</p>
  {/each}
  {#each saves.leftOut as folder (folder)}
    <p><small>{t.leftOut(folder)}</small></p>
  {/each}
  {#if saves.statesLeft}<p><small>{t.statesLeft(saves.statesLeft)}</small></p>{/if}
  <p><small>{t.neverWritten}</small></p>
  <Tick label={t.states} checked={saves.states} ontick={onstates} />
  <p><small>{t.statesText}</small></p>
  {#if saves.backupId !== null && !undone}
    <Button kind="link" onclick={onundo}>{t.undo}</Button>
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
