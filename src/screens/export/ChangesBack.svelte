<script lang="ts">
  import { text } from '../../lib/text'
  import type { ExportUpdate } from '../../lib/types'

  let { update }: { update: ExportUpdate } = $props()
  const back = $derived(update.changesBack)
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
  <div class="kicker">{text.export.cameBack(update.destination)}</div>
  {#each lines as line (line)}
    <p>{line}</p>
  {:else}
    <p>{text.export.nothingBack}</p>
  {/each}
  {#each back.unreadable as list (list)}
    <p class="bad">{text.export.unreadableBack(list)}</p>
  {/each}
  {#if back.cannot.length}
    <p><small>{text.export.cannotBack(update.destination, kept)}</small></p>
  {/if}
</section>

<style>
  .bad {
    color: var(--bad);
  }
</style>
