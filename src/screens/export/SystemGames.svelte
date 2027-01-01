<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { bytes, titleWithVersion, versionOf } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { GameRow } from '../../lib/types'
  import Tick from '../../parts/Tick.svelte'
  import VirtualRows from '../../parts/VirtualRows.svelte'
  import { gamesOf, task } from './task.svelte'

  /** The games of one system. A long list scrolls in its own box and loads what is in view. */
  let { system, total, search }: { system: string; total: number; search: string } = $props()

  const ROW = 30
  const PAGE = 100
  let pages = $state.raw<Record<number, GameRow[]>>({})
  let scrollTop = $state(0)
  const asked = new Set<number>()

  async function load(first: number, last: number) {
    for (let page = Math.floor(first / PAGE); page <= Math.floor(last / PAGE); page++) {
      if (asked.has(page)) continue
      asked.add(page)
      try {
        const { rows } = await api.listGames(gamesOf(system, search), page * PAGE, PAGE)
        pages = { ...pages, [page]: rows }
      } catch (error) {
        asked.delete(page)
        app.fail(error)
        return
      }
    }
  }

  const sizeOrStatus = (game: GameRow) => {
    if (game.status === 'verified') return bytes(game.bytes)
    return game.missingDisc ? text.status.discMissing : text.status[game.status]
  }
</script>

<div class="games" style:height="{Math.min(total * ROW, 10.5 * ROW)}px">
  <VirtualRows
    {total}
    rowHeight={ROW}
    bind:scrollTop
    onview={(first, last) => void load(Math.max(0, first - 12), Math.min(total - 1, last + 12))}
  >
    {#snippet row(index)}
      {const game = $derived(pages[Math.floor(index / PAGE)]?.[index % PAGE])}
      <div class="game" style:height="{ROW}px">
        {#if game}
          <span class="title" title={titleWithVersion(game)}>
            <Tick
              label={game.title}
              note={versionOf(game)}
              checked={task.isTicked(system, game.id)}
              ontick={(on) => task.tick(system, [game.id], on)}
            />
          </span>
          <small>{sizeOrStatus(game)}</small>
        {/if}
      </div>
    {/snippet}
  </VirtualRows>
</div>

<style>
  .games {
    display: flex;
    margin-left: 24px;
  }
  .game {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding-left: 3px;
  }
  .title {
    flex: 1;
  }
  .title :global(label) {
    max-width: 100%;
  }
  .title :global(label span) {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
