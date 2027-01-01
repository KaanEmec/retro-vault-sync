<script lang="ts">
  import { api } from '../../lib/api'
  import { app, everyGame } from '../../lib/app.svelte'
  import { versionOf } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { GameList, GamePage } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import SearchField from '../../parts/SearchField.svelte'
  import SystemMark from '../../parts/SystemMark.svelte'
  import Tick from '../../parts/Tick.svelte'

  /** Finds games of every system and adds the ticked ones at the end of the list. */
  let { list, inList, onclose }: { list: GameList; inList: number[]; onclose: () => void } =
    $props()
  const t = text.lists
  const shown = 20

  let search = $state('')
  let found = $state.raw<GamePage | null>(null)
  let ticked = $state.raw<number[]>([])

  $effect(() => {
    const words = search
    api.listGames({ ...everyGame, text: words }, 0, shown).then(
      (page) => words === search && (found = page),
      (error) => app.fail(error),
    )
  })

  function tick(id: number, on: boolean) {
    ticked = on ? [...ticked, id] : ticked.filter((other) => other !== id)
  }

  async function add() {
    onclose()
    try {
      await api.addToGameList(list.id, ticked)
    } catch (error) {
      app.fail(error)
    }
  }
</script>

<Dialog title={t.addTitle(list.name)} width={580} {onclose}>
  <SearchField label={t.search} value={search} onsearch={(words) => (search = words)} />
  {#if found}
    <ul>
      {#each found.rows as game (game.id)}
        {const there = $derived(inList.includes(game.id))}
        <li class="between">
          <Tick
            label={game.title}
            note={versionOf(game)}
            checked={there || ticked.includes(game.id)}
            disabled={there}
            ontick={(on) => tick(game.id, on)}
          />
          <span class="line">
            {#if there}<small>{t.inList}</small>{/if}
            <SystemMark system={game.system} name={app.systemName(game.system)} />
          </span>
        </li>
      {:else}
        <li>{text.export.noMatch}</li>
      {/each}
    </ul>
    <small>{t.shown(found.rows.length, found.total)}</small>
  {/if}
  {#snippet actions()}
    <Button kind="primary" icon="plus" disabled={!ticked.length} onclick={add}>
      {t.addSome(ticked.length)}
    </Button>
  {/snippet}
</Dialog>

<style>
  ul {
    list-style: none;
    margin: 12px 0 8px;
    padding: 0;
  }
  li {
    padding: 5px 0;
    border-bottom: 1px solid var(--line);
  }
</style>
