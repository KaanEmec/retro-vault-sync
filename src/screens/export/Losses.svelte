<script lang="ts">
  import { text } from '../../lib/text'
  import type { Loss } from '../../lib/types'
  import Info from '../../parts/Info.svelte'

  /** What a destination has no place for. The person's own edits come first. */
  let { losses }: { losses: Loss[] } = $props()

  const sorted = $derived([
    ...losses.filter((loss) => loss.kind === 'edit'),
    ...losses.filter((loss) => loss.kind !== 'edit'),
  ])
  function name({ kind, field, mediaKind }: Loss): string {
    if (mediaKind) return text.media[mediaKind]
    if (!field) return text.export.renamedFiles
    return kind === 'edit' ? text.export.edited(field) : text.fields[field]
  }
</script>

<section class="part">
  <div class="kicker">{text.export.staysBehind}</div>
  {#each sorted as loss, i (i)}
    <Info name={name(loss)}>
      {text.common.games(loss.games)}
      {#if loss.example}
        <br /><small>{text.export.example(loss.example.vault, loss.example.destination)}</small>
      {/if}
    </Info>
  {/each}
</section>
