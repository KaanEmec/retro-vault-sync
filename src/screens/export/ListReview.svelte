<script lang="ts">
  import { app } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import type { ExportPlan, MissingGame } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Info from '../../parts/Info.svelte'
  import Notice from '../../parts/Notice.svelte'
  import ManageList from '../lists/ManageList.svelte'
  import { task } from './task.svelte'

  /** The game list that this export is for: its file, how many games it names, and each game it
   *  doesn't name. */
  let { plan }: { plan: ExportPlan } = $props()
  const t = text.export
  /** Missing games shown before Show all. */
  const first = 20

  let all = $state(false)
  let renaming = $state(false)
  const list = $derived(plan.gameLists.find((one) => one.id === task.list))
  const own = $derived(app.summary?.gameLists.find((one) => one.id === task.list))
  const shown = $derived(all ? (list?.missing ?? []) : (list?.missing.slice(0, first) ?? []))

  const why = (game: MissingGame) => (game.reason ? t.listBehind(game.reason) : t.listNotThere)
</script>

{#if list}
  <section class="part" aria-label={t.gameList(list.name)}>
    <div class="kicker">{t.gameList(list.name)}</div>
    {#if !list.place && list.noLists}
      <Notice icon="warn" tone="warn" title={t.noListFormat} text={list.why ?? undefined}>
        {#snippet action()}
          <Button kind="link" onclick={() => task.onlyGames()}>{t.onlyGames}</Button>
        {/snippet}
      </Notice>
    {:else if !list.place}
      <Notice icon="warn" tone="warn" title={t.listRefused} text={list.why ?? undefined}>
        {#snippet action()}
          {#if own && !own.broken}
            <Button kind="link" onclick={() => (renaming = true)}>{t.renameList}</Button>
          {/if}
        {/snippet}
      </Notice>
    {:else}
      <Info name={t.listFile} value={list.place} />
      <fieldset>
        <legend>{t.listWhich}</legend>
        {#each [true, false] as only (only)}
          <label>
            <input
              type="radio"
              name="list-games"
              checked={task.listOnly === only}
              onchange={() => task.chooseListOnly(only)}
            />
            <span>
              <b>{only ? t.listOnly : t.listAll}</b>
              <small>{only ? t.listOnlyText : t.listAllText}</small>
            </span>
          </label>
        {/each}
      </fieldset>
      <p aria-live="polite"><b>{t.listShows(list.entries, plan.target.productName)}</b></p>
      {#if own?.rule === null && list.order && list.entries > 1}
        <p><small>{list.order}</small></p>
      {/if}
      {#if list.missing.length}
        <p>{t.listMissingGames(list.missing.length)}</p>
        <ul>
          {#each shown as game (game.id)}
            <li class="between">
              <span>{game.title}</span>
              <small>{why(game)}</small>
            </li>
          {/each}
        </ul>
        {#if list.missing.length > shown.length}
          <Button kind="link" onclick={() => (all = true)}>
            {t.showAllMissing(list.missing.length)}
          </Button>
        {/if}
      {/if}
    {/if}
  </section>
{/if}

{#if renaming && own}
  <ManageList list={own} onclose={() => (renaming = false)} />
{/if}

<style>
  fieldset {
    margin: 14px 0;
    padding: 0;
    border: 0;
  }
  legend {
    font-weight: 600;
    margin-bottom: 6px;
  }
  label {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 5px 0;
  }
  label span {
    display: grid;
  }
  ul {
    list-style: none;
    margin: 8px 0;
    padding: 0;
  }
  li {
    padding: 4px 0;
    border-bottom: 1px solid var(--line);
  }
  li > span {
    overflow-wrap: anywhere;
  }
</style>
