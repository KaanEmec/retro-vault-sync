<script lang="ts">
  import { text } from '../../lib/text'
  import type { OtherLibrary } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Line from './Line.svelte'
  import { wizard } from './wizard.svelte'

  /** The other launchers in the folder. One click reads another one instead. */
  let { others }: { others: OtherLibrary[] } = $props()
</script>

{#if others.length}
  <div class="lines" role="group" aria-label={text.import.others}>
    {#each others as other (`${other.product} ${other.root}`)}
      <Line icon="stack" title={text.import.other(other)} text={text.import.otherText(other)}>
        {#snippet end()}
          {#if other.canRead}
            <Button onclick={() => wizard.readOther(other)}>{text.import.readOther(other)}</Button>
          {/if}
        {/snippet}
      </Line>
    {/each}
  </div>
{/if}
