<script lang="ts">
  import { tick, untrack } from 'svelte'
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { titleWithVersion, versionOf } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { GameList, GameRow } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Notice from '../../parts/Notice.svelte'
  import SystemMark from '../../parts/SystemMark.svelte'
  import AddGames from './AddGames.svelte'
  import ManageList from './ManageList.svelte'

  /** One list: its games in order, to move, remove, add and export. They come a page at a time. */
  let { list }: { list: GameList } = $props()
  const t = text.lists
  const page = 200

  let rows = $state.raw<GameRow[]>([])
  let total = $state(0)
  let loaded = $state(false)
  let dialog = $state<'add' | 'manage' | null>(null)
  /** Read aloud after a move or a removal. */
  let said = $state('')
  /** Changes made here since a load started, which its answer doesn't know yet. */
  let changes = 0
  /** Changes go to the engine one after the other. A load waits for them. */
  let saving: Promise<unknown> = Promise.resolve()

  const byHand = $derived(!list.rule && !list.broken)

  /** Loads the shown games again, at least one page. */
  async function load() {
    if (list.broken) return
    await saving
    const before = changes
    try {
      const next = await api.gameListGames(list.id, 0, Math.max(page, rows.length))
      if (before !== changes) return
      ;[rows, total, loaded] = [next.rows, next.total, true]
    } catch (error) {
      app.fail(error, load)
    }
  }

  /** The page on its way, so that a second press doesn't load it again. */
  let coming: Promise<void> | null = null

  function more() {
    coming ??= nextPage().finally(() => (coming = null))
    return coming
  }

  async function nextPage() {
    await saving
    const before = changes
    try {
      const next = await api.gameListGames(list.id, rows.length, page)
      if (before === changes) [rows, total] = [[...rows, ...next.rows], next.total]
    } catch (error) {
      app.fail(error)
    }
  }

  $effect(() => {
    void app.summary
    // A move sends no news and a removal here is shown already. A list by hand loads again only
    // when its number of games is another, as after adding some or removing them from the vault.
    // One by rule changes with any change to its games.
    untrack(() => {
      if (!loaded || list.rule || list.games !== total) void load()
    })
  })

  /** Sends a change after those before it. A failure shows the list as it is. */
  function save(change: () => Promise<unknown>) {
    changes++
    saving = saving.then(change).catch((error) => {
      app.fail(error)
      void load()
    })
  }

  /** `control` is what had the focus, so that it has it again at the new place. */
  async function move(from: number, to: number, control: string) {
    if (to < 0 || to >= total) return
    // The next game isn't shown yet.
    if (to >= rows.length) await more()
    const games = [...rows]
    const [game] = games.splice(from, 1)
    games.splice(to, 0, game!)
    rows = games
    save(() => api.moveInGameList(list.id, game!.id, to))
    said = t.moved(titleWithVersion(game!), to + 1, total)
    await tick()
    const row = document.querySelector<HTMLElement>(`[data-game="${game!.id}"]`)
    const button = row?.querySelector<HTMLElement>(`[data-control="${control}"]`)
    ;(button ?? row)?.focus()
  }

  /** The window's `holdFocus` gives the focus to the next row. */
  function remove(at: number) {
    const game = rows[at]!
    rows = rows.filter((other) => other !== game)
    total--
    save(() => api.removeFromGameList(list.id, [game.id]))
    said = t.removed(titleWithVersion(game))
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
  {:else if loaded}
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
          <span class="title">
            <b>{game.title}</b>
            {#if versionOf(game)}<small>{versionOf(game)}</small>{/if}
          </span>
          {#if byHand}
            <span class="tools">
              <Button
                kind="icon"
                icon="up"
                label={t.up(titleWithVersion(game))}
                aria-disabled={at === 0}
                data-control="up"
                onclick={() => move(at, at - 1, 'up')}
              />
              <Button
                kind="icon"
                icon="down"
                label={t.down(titleWithVersion(game))}
                aria-disabled={at === total - 1}
                data-control="down"
                onclick={() => move(at, at + 1, 'down')}
              />
              <Button
                kind="icon"
                icon="close"
                label={t.remove(titleWithVersion(game))}
                onclick={() => remove(at)}
              />
            </span>
          {/if}
        </li>
      {/each}
    </ol>
    {#if total > rows.length}
      <p class="line">
        {t.more(total - rows.length)}
        <Button kind="link" onclick={more}>
          {t.showMore(Math.min(page, total - rows.length))}
        </Button>
      </p>
    {/if}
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
    gap: 8px;
    padding: 6px 4px;
    border-bottom: 1px solid var(--line);
  }
  .title {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .title small {
    display: block;
  }
  .at {
    min-width: 2ch;
    text-align: right;
  }
  .tools {
    display: flex;
    flex: none;
  }
  li:hover,
  li:focus-within {
    background: var(--soft);
  }
</style>
