<script lang="ts">
  import { tick } from 'svelte'
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import type { GameList, GamePage, GameRow } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Notice from '../../parts/Notice.svelte'
  import SystemMark from '../../parts/SystemMark.svelte'
  import AddGames from './AddGames.svelte'
  import ManageList from './ManageList.svelte'

  /** One list: its games in order, to move, remove, add and export. */
  let { list }: { list: GameList } = $props()
  const t = text.lists
  /** A list by rule shows its first games only. One by hand shows all, to put them in order. */
  const preview = 200

  let page = $state.raw<GamePage | null>(null)
  let dialog = $state<'add' | 'manage' | null>(null)
  /** Read aloud after a move or a removal. */
  let said = $state('')
  /** Changes made here since a load started, which its answer doesn't know yet. */
  let changes = 0
  let saving: Promise<unknown> = Promise.resolve()

  const byHand = $derived(!list.rule && !list.broken)
  const rows = $derived(page?.rows ?? [])
  const total = $derived(page?.total ?? 0)

  async function load() {
    if (list.broken) return
    const before = changes
    try {
      const limit = list.rule ? preview : Number.MAX_SAFE_INTEGER
      const loaded = await api.gameListGames(list.id, 0, limit)
      if (before === changes) page = loaded
    } catch (error) {
      app.fail(error, load)
    }
  }
  $effect(() => {
    // Removed games, a yes to an offer or a ticked favourite change what it holds.
    void app.summary
    void load()
  })

  /** Shows the new order at once, and saves one order after the other. */
  function keep(games: GameRow[]) {
    changes++
    page = { ...page!, rows: games, total: games.length }
    const ids = games.map((game) => game.id)
    saving = saving.then(() => api.setGameList(list.id, ids)).catch((error) => app.fail(error))
  }

  /** `control` is what had the focus, so that it has it again at the new place. */
  async function move(from: number, to: number, control: string) {
    if (to < 0 || to >= rows.length) return
    const games = [...rows]
    const [game] = games.splice(from, 1)
    games.splice(to, 0, game!)
    keep(games)
    said = t.moved(game!.title, to + 1, games.length)
    await tick()
    const row = document.querySelector<HTMLElement>(`[data-game="${game!.id}"]`)
    const button = row?.querySelector<HTMLElement>(`[data-control="${control}"]`)
    ;(button ?? row)?.focus()
  }

  async function remove(at: number) {
    const game = rows[at]!
    keep(rows.filter((other) => other !== game))
    said = t.removed(game.title)
    await tick()
    const next =
      document.querySelectorAll<HTMLElement>('[data-game]')[Math.min(at, rows.length - 1)]
    next?.focus()
  }

  function onkeydown(event: KeyboardEvent, at: number) {
    const up = event.key === 'ArrowUp'
    if (!byHand || !event.altKey || !(up || event.key === 'ArrowDown')) return
    event.preventDefault()
    const control = (event.target as HTMLElement).dataset.control ?? 'row'
    void move(at, at + (up ? -1 : 1), control)
  }
</script>

<aside class="well" aria-label={list.name}>
  <div class="between">
    <h3>{list.name}</h3>
    <Button
      kind="icon"
      icon="edit"
      label={t.manage(list.name)}
      onclick={() => (dialog = 'manage')}
    />
  </div>
  {#if list.broken}
    <Notice icon="warn" tone="warn" title={t.broken} />
  {:else if page}
    <p>
      {list.rule
        ? t.byRule(
            t.rule(list.rule, (id) => app.systemName(id)),
            total,
          )
        : t.byHand(total)}
    </p>
    <div class="actions">
      {#if byHand}
        <Button icon="plus" onclick={() => (dialog = 'add')}>{t.add}</Button>
      {/if}
      <Button
        kind="primary"
        icon="export"
        disabled={!total}
        onclick={() => app.go({ name: 'export', list: list.id })}
      >
        {t.export}
      </Button>
    </div>
    {#if !total}
      <p>{t.empty}</p>
    {:else if byHand}
      <p class="keys"><small>{t.keys}</small></p>
    {/if}
    <ol>
      {#each rows as game, at (game.id)}
        <!-- A row by hand takes the focus, so that Alt+Up and Alt+Down move it. -->
        <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
        <li
          tabindex={byHand ? 0 : undefined}
          data-game={game.id}
          data-control="row"
          onkeydown={(event) => onkeydown(event, at)}
        >
          <small class="at">{at + 1}</small>
          <SystemMark system={game.system} name={app.systemName(game.system)} />
          <b>{game.title}</b>
          {#if byHand}
            <span class="tools">
              <Button
                kind="icon"
                icon="up"
                label={t.up(game.title)}
                aria-disabled={at === 0}
                data-control="up"
                onclick={() => move(at, at - 1, 'up')}
              />
              <Button
                kind="icon"
                icon="down"
                label={t.down(game.title)}
                aria-disabled={at === rows.length - 1}
                data-control="down"
                onclick={() => move(at, at + 1, 'down')}
              />
              <Button
                kind="icon"
                icon="close"
                label={t.remove(game.title)}
                onclick={() => remove(at)}
              />
            </span>
          {/if}
        </li>
      {/each}
    </ol>
    {#if total > rows.length}<p>{t.more(total - rows.length)}</p>{/if}
  {/if}
  <p class="sr-only" role="status">{said}</p>
</aside>

{#if dialog === 'add'}
  <AddGames {list} inList={rows.map((game) => game.id)} onclose={() => (dialog = null)} />
{:else if dialog === 'manage'}
  <ManageList {list} onclose={() => (dialog = null)} />
{/if}

<style>
  .actions {
    margin-top: 14px;
  }
  .keys {
    margin-top: 12px;
  }
  ol {
    list-style: none;
    margin: 12px 0 0;
    padding: 0;
  }
  li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 4px;
    border-bottom: 1px solid var(--line);
  }
  li > b {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .at {
    min-width: 2ch;
    text-align: right;
  }
  .tools {
    display: flex;
  }
</style>
