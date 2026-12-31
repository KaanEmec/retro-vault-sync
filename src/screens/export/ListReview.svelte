<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import type { ExportPlan, GameRow } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Info from '../../parts/Info.svelte'
  import Notice from '../../parts/Notice.svelte'
  import { task } from './task.svelte'

  /** The game list that this export is for: its file, the games it will name, and the others. */
  let { plan }: { plan: ExportPlan } = $props()
  const t = text.export
  const shown = 200

  let games = $state.raw<GameRow[]>([])
  const list = $derived(plan.gameLists.find((one) => one.id === task.list))
  const byHand = $derived(app.summary?.gameLists.find((one) => one.id === task.list)?.rule === null)
  const missing = $derived(new Map(list?.missing.map((game) => [game.id, game])))

  $effect(() => {
    void app.summary
    api.gameListGames(task.list!, 0, shown).then(
      (page) => (games = page.rows),
      (error) => app.fail(error),
    )
  })

  /** What the launcher will show of a game. */
  function shows(id: number) {
    const game = missing.get(id)
    if (!game) return t.listNamed
    return game.reason ? t.listBehind(game.reason) : t.listNotThere
  }
</script>

{#if list}
  <section class="part" aria-label={t.gameList(list.name)}>
    <div class="kicker">{t.gameList(list.name)}</div>
    {#if !list.place}
      <Notice icon="warn" tone="warn" title={t.noListFormat} text={list.why ?? undefined}>
        {#snippet action()}
          <Button kind="link" onclick={() => task.onlyGames()}>{t.onlyGames}</Button>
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
      {#if byHand && list.order && list.entries > 1}
        <p><small>{list.order}</small></p>
      {/if}
      <ol>
        {#each games as game (game.id)}
          <li class="between">
            <span>{game.title}</span>
            <small>{shows(game.id)}</small>
          </li>
        {/each}
      </ol>
    {/if}
  </section>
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
  ol {
    margin: 10px 0 0;
    padding-left: 22px;
  }
  li {
    padding: 4px 0;
    border-bottom: 1px solid var(--line);
  }
  li > span {
    overflow-wrap: anywhere;
  }
</style>
