<script lang="ts">
  import { api } from '../../lib/api'
  import { app, everyGame } from '../../lib/app.svelte'
  import { versionOf } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { GameRow } from '../../lib/types'
  import Row from '../../parts/Row.svelte'
  import SearchField from '../../parts/SearchField.svelte'

  /** Finds the game that a picture belongs to. */
  let { chosen = $bindable() }: { chosen: number | null } = $props()
  const t = text.attention
  const MOST = 8

  let typed = $state('')
  let games = $state.raw<GameRow[]>([])
  let more = $state(0)
  let turn = 0

  async function search(value: string) {
    typed = value.trim()
    chosen = null
    const mine = ++turn
    try {
      const page = typed
        ? await api.listGames({ ...everyGame, text: typed }, 0, MOST)
        : { rows: [], total: 0 }
      if (mine !== turn) return
      games = page.rows
      more = page.total - page.rows.length
    } catch (error) {
      app.fail(error)
    }
  }
</script>

<section aria-label={t.whichGame}>
  <h3 class="kicker">{t.whichGame}</h3>
  <SearchField label={t.findGame} value={typed} onsearch={search} />
  {#each games as game (game.id)}
    <Row
      icon="cart"
      title={game.title}
      text={[versionOf(game), app.systemName(game.system)].filter(Boolean).join(' · ')}
      chosen={chosen === game.id}
      onclick={() => (chosen = game.id)}
    />
  {/each}
  <p role="status">
    {#if typed && !games.length}{t.noGame}{:else if more}{t.moreGames(more)}{/if}
  </p>
</section>

<style>
  h3 {
    margin-bottom: 8px;
  }
</style>
