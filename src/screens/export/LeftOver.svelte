<script lang="ts">
  import { text } from '../../lib/text'
  import type { ExportUpdate } from '../../lib/types'
  import Tick from '../../parts/Tick.svelte'
  import { task } from './task.svelte'

  /** Games of an update that nothing chosen needs. Their files stay without a yes (D-90). */
  let { update }: { update: ExportUpdate } = $props()
  const card = $derived(task.path ? task.placeName(task.path) : '')
  const words = text.remembered
</script>

<section class="part">
  <div class="kicker">{words.goneTitle(update.leftOver.length)}</div>
  <p>{words.goneText(card)}</p>
  {#each update.leftOver as game (game.id)}
    <div class="between">
      <Tick
        label={words.remove(game.title, card)}
        checked={task.remove.includes(game.id)}
        ontick={(on) => task.tickRemove(game.id, on)}
      />
      <small>
        {game.chosen ? words.oldPlace : words.files(game.files)}
        {#if game.changed.length}· {words.changedStay(game.changed.length)}{/if}
      </small>
    </div>
  {/each}
  <p><small>{words.alwaysStay}</small></p>
</section>
