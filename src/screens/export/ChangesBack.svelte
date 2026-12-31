<script lang="ts">
  import { text } from '../../lib/text'
  import type { ChangesBack } from '../../lib/types'
  import Button from '../../parts/Button.svelte'

  /** `onundo` takes it all back, as one change. */
  let {
    destination,
    back,
    undone = false,
    onundo,
  }: { destination: string; back: ChangesBack; undone?: boolean; onundo?: () => void } = $props()
  /** What came back, one line each. */
  const lines = $derived(
    [
      back.favourites ? text.export.favouritesBack(back.favourites) : '',
      back.played ? text.export.playedBack(back.played) : '',
      back.questions ? text.export.questionsBack(back.questions) : '',
    ].filter(Boolean),
  )
  const kept = $derived(back.cannot.map((field) => text.fields[field].toLowerCase()).join(', '))
</script>

<section class="part">
  <div class="kicker">{text.export.cameBack(destination)}</div>
  {#if undone}
    <p>{text.remembered.undone}</p>
  {:else}
    {#each lines as line (line)}
      <p>{line}</p>
    {:else}
      <p>{text.export.nothingBack}</p>
    {/each}
    {#if onundo && lines.length}
      <div class="between">
        <small>{text.remembered.inVault}</small>
        <Button kind="link" icon="undo" onclick={onundo}>{text.remembered.undo}</Button>
      </div>
    {/if}
  {/if}
  {#each back.unreadable as list (list)}
    <p class="bad">{text.export.unreadableBack(list)}</p>
  {/each}
  {#if back.cannot.length}
    <p><small>{text.export.cannotBack(destination, kept)}</small></p>
  {/if}
</section>

<style>
  .bad {
    color: var(--bad);
  }
</style>
