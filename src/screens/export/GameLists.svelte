<script lang="ts">
  import { text } from '../../lib/text'
  import type { ExportList, ExportPlan, MissingGame } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Tick from '../../parts/Tick.svelte'
  import { task } from './task.svelte'

  /** The vault's game lists that can go along, and what the launcher will show of each. */
  let { plan }: { plan: ExportPlan } = $props()

  /** Games that the person didn't choose for this export, and those that stay behind. */
  const unchosen = (list: ExportList) => list.missing.filter((game) => game.reason === null)
  const behind = (list: ExportList) => list.missing.filter((game) => game.reason !== null)
  const titles = (games: MissingGame[]) => games.map((game) => game.title).join(', ')
  /** The list that the export is for has a part of its own. */
  const others = $derived(plan.gameLists.filter((list) => list.id !== task.list))
</script>

{#if others.length || plan.switch}
  <section class="part">
    <div class="kicker">{text.export.gameLists}</div>
    {#each others as list (list.id)}
      <div class="list">
        <div class="between">
          <Tick
            label={list.name}
            checked={task.gameLists.includes(list.id)}
            ontick={(on) => task.tickList(list.id, on)}
          />
          {#if list.chosen && list.place}
            <small>{text.export.listEntries(list.entries, list.place)}</small>
          {/if}
        </div>
        {#if list.chosen && list.why}
          <small>{list.why}</small>
        {/if}
        {#if unchosen(list).length}
          <small>
            {text.export.listMissing(titles(unchosen(list)), unchosen(list).length)}
            <Button
              kind="link"
              onclick={() => task.addGames(unchosen(list).map((game) => game.id))}
            >
              {text.export.addMissing(unchosen(list).length)}
            </Button>
          </small>
        {/if}
        {#each behind(list) as game (game.id)}
          <small>{text.export.listLeftOut(game.title, game.reason!)}</small>
        {/each}
      </div>
    {/each}
    {#if plan.switch}
      <div class="list">
        {#if plan.switch.isThere}
          <Tick
            label={text.export.switchOn(plan.switch.names.join(', '), plan.target.productName)}
            checked={task.switchOnLists}
            ontick={(on) => task.switchOn(on)}
          />
          <small>{text.export.switchOnText(plan.switch.place)}</small>
        {:else}
          <small>{text.export.switchMissing(plan.switch.place)}</small>
        {/if}
      </div>
    {/if}
  </section>
{/if}

<style>
  .list {
    margin: 10px 0;
  }
  .list > small {
    display: block;
  }
</style>
