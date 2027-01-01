<script lang="ts">
  import { tick, untrack } from 'svelte'
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { bytes, number, titleWithVersion, versionOf } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { GameList, GameRow } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Notice from '../../parts/Notice.svelte'
  import Status from '../../parts/Status.svelte'
  import SystemMark from '../../parts/SystemMark.svelte'
  import GameDetails from '../details/GameDetails.svelte'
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
  let details = $state<number | null>(null)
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
      if (details !== null && !rows.some((game) => game.id === details)) details = null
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
    // A manual list also needs fresh titles when a game is edited in its details dialog.
    // Local reordering and removal are already shown. Rules can change with any game edit.
    untrack(() => {
      if (!loaded || list.rule || list.games !== total || details !== null) void load()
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

<aside class={{ manual: byHand }} aria-label={list.name}>
  <header>
    <div class="identity">
      <span class="glyph">
        <svg
          aria-hidden="true"
          viewBox="0 0 28 28"
          fill="none"
          stroke="currentColor"
          stroke-width="1.8"
          stroke-linecap="round"
          stroke-linejoin="round"
        >
          <path
            d="M5 3.5h15a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-14a2 2 0 0 1 2-2ZM11 9h7m-7 4h7m-7 4h4M7.5 9h.1M7.5 13h.1M7.5 17h.1M8 25h13a5 5 0 0 0 5-5V8"
          />
        </svg>
      </span>
      <div>
        <h3>{list.name}</h3>
        {#if loaded && !list.broken}
          <p>
            {list.rule
              ? t.byRule(
                  t.rule(list.rule, (id) => app.systemName(id)),
                  total,
                )
              : t.byHand(total)}
          </p>
        {/if}
      </div>
    </div>
    <div class="line">
      <Button icon="edit" label={t.manage(list.name)} onclick={() => (dialog = 'manage')}>
        {text.details.manage}
      </Button>
      {#if !list.broken && loaded}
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
      {/if}
    </div>
    {#if byHand && total && loaded && !list.broken}
      <small class="keys">{t.keys}</small>
    {/if}
  </header>
  {#if list.broken}
    <div class="message"><Notice icon="warn" tone="warn" title={t.broken} /></div>
  {:else if !loaded}
    <p class="message" role="status">{text.common.loading}</p>
  {:else if !total}
    <p class="message">{byHand ? t.empty : text.vault.noMatch}</p>
  {:else}
    <div class="columns" aria-hidden="true">
      <span class="at">#</span>
      <span>{text.fields.title}</span>
      <span>{text.vault.sort.system}</span>
      <span class="region">{text.vault.region}</span>
      <span class="size">{text.vault.sort.bytes}</span>
      <span class="status">{text.vault.status}</span>
    </div>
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
          <small class="at">{number(at + 1)}</small>
          <button
            type="button"
            class="title"
            data-control="title"
            title={titleWithVersion(game)}
            onclick={() => (details = game.id)}
          >
            <b>{game.title}</b>
            {#if versionOf(game)}<small>{versionOf(game)}</small>{/if}
          </button>
          <SystemMark system={game.system} name={app.systemName(game.system)} />
          <span class="region">{game.region || '—'}</span>
          <span class="size">{bytes(game.bytes)}</span>
          <span class="status">
            <Status status={game.status} missingDisc={game.missingDisc} set={game.arcadeSet} />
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
      <p class="line more">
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
{:else if details !== null}
  <Dialog title={text.details.label} width={800} onclose={() => (details = null)}>
    <GameDetails layout="dialog" gameId={details} />
  </Dialog>
{/if}

<style>
  aside {
    --gap: clamp(10px, 1.25vw, 20px);
    --base: 34px minmax(0, 1fr) 62px;
    --columns: var(--base) 105px 78px 132px;
    min-height: 0;
    overflow: auto;
    scroll-padding-top: 42px;
    background: var(--bg);
  }
  .manual .columns,
  .manual li {
    grid-template-columns: var(--columns) 96px;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    padding: var(--pad) var(--panel);
    gap: 9px 16px;
    background: linear-gradient(
      110deg,
      color-mix(in srgb, var(--accent) 9%, var(--bg)),
      var(--bg) 66%
    );
  }
  .identity {
    flex: 1 1 225px;
    display: flex;
    gap: 14px;
    align-items: center;
  }
  .glyph {
    flex: none;
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    color: #75efd2;
    background: linear-gradient(
      120deg,
      #142439 76%,
      #75efd2 76% 82%,
      #142439 82% 85%,
      #ffa365 85% 91%,
      #142439 91%
    );
    border-radius: 11px;
  }
  .glyph svg {
    width: 27px;
  }
  h3 {
    font-size: 22px;
    letter-spacing: -0.025em;
  }
  header p {
    margin-top: 4px;
  }
  .message {
    padding: var(--panel);
  }
  .more {
    padding: 12px var(--panel);
  }
  .keys {
    flex-basis: 100%;
  }
  .columns,
  li {
    display: grid;
    grid-template-columns: var(--columns);
    align-items: center;
    column-gap: var(--gap);
    padding-inline: var(--panel);
    color: var(--muted);
    border-bottom: 1px solid var(--line);
  }
  .columns {
    background: var(--bar);
    border-top: 1px solid var(--line);
    font-size: 12px;
    font-weight: 600;
    min-height: 36px;
    position: sticky;
    top: 0;
    z-index: 1;
  }
  ol {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li {
    min-height: 48px;
    padding-block: 5px;
    outline-offset: -2px;
  }
  .title {
    text-align: left;
    color: var(--text);
    font-size: 14px;
    min-height: var(--control);
    justify-self: start;
    max-width: 100%;
  }
  .title:hover b,
  .title:focus-visible b {
    color: var(--accent);
    text-decoration: underline;
  }
  .title small {
    display: block;
    margin-top: 2px;
    font-weight: 400;
  }
  .at,
  .size {
    text-align: right;
  }
  .tools {
    display: flex;
    justify-content: flex-end;
  }
  .tools :global(button:last-child) {
    margin-left: 8px;
  }
  .tools :global(button:last-child:is(:hover, :focus-visible)) {
    color: var(--bad);
  }
  li:hover,
  li:focus-within {
    background: var(--tint);
  }
  @media (max-width: 1020px) {
    aside {
      --columns: var(--base) 105px 132px;
    }
    .size {
      display: none;
    }
  }
  @media (max-width: 920px) {
    aside {
      --columns: var(--base) 132px;
    }
    .region {
      display: none;
    }
  }
  @media (max-width: 820px) {
    aside {
      --columns: var(--base);
    }
    .status {
      display: none;
    }
  }
  @media (max-width: 730px) {
    header {
      gap: 8px;
      padding-block: 8px;
    }
    .glyph {
      width: 38px;
      height: 38px;
    }
    .glyph svg {
      width: 22px;
    }
    h3 {
      font-size: 19px;
    }
  }
</style>
