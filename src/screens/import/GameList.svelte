<script lang="ts">
  import { bytes } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { ImportGame } from '../../lib/types'
  import Icon from '../../parts/Icon.svelte'
  import SystemMark from '../../parts/SystemMark.svelte'
  import Tick from '../../parts/Tick.svelte'
  import VirtualRows from '../../parts/VirtualRows.svelte'
  import { wizard } from './wizard.svelte'

  /** The games that search and filters show, however many. Only rows in view are drawn. A tick
   *  adds a game to the one selection, Shift with a click ticks a range. */
  let { games }: { games: ImportGame[] } = $props()

  const ROW = 40
  const id = $props.id()
  let scrollTop = $state(0)
  let active = $state(0)
  let last = -1
  let list = $state<HTMLElement>()
  let rows = $state<ReturnType<typeof VirtualRows>>()
  const ticked = $derived(wizard.share(games))
  const names = $derived(new Map(wizard.groups.map((group) => [group.id, group])))

  $effect(() => {
    void games
    active = 0
    last = -1
  })

  function toggle(at: number, range: boolean) {
    const from = range && last >= 0 ? Math.min(at, last) : at
    const to = range && last >= 0 ? Math.max(at, last) : at
    const on =
      range && last >= 0 ? wizard.isTicked(games[last]!.id) : !wizard.isTicked(games[at]!.id)
    wizard.tick(
      games.slice(from, to + 1).map((game) => game.id),
      on,
    )
    active = last = at
  }

  function onkeydown(event: KeyboardEvent) {
    const page = Math.max(1, Math.floor((list?.clientHeight ?? ROW * 10) / ROW) - 1)
    const step = (
      {
        ArrowDown: 1,
        ArrowUp: -1,
        PageDown: page,
        PageUp: -page,
        Home: -Infinity,
        End: Infinity,
      } as Record<string, number>
    )[event.key]
    if (step) {
      event.preventDefault()
      active = Math.max(0, Math.min(games.length - 1, active + step))
      rows?.reveal(active)
    } else if (event.key === ' ' && games.length) {
      event.preventDefault()
      toggle(active, event.shiftKey)
    }
  }
</script>

<div class="table">
  <div class="tr th">
    <Tick
      bare
      label={text.import.selectShown(games.length)}
      checked={ticked > 0 && ticked === games.length}
      partly={ticked > 0 && ticked < games.length}
      disabled={!games.length}
      ontick={(on) =>
        wizard.tick(
          games.map((game) => game.id),
          on,
        )}
    />
    <span>{text.import.columns.system}</span>
    <span>{text.import.columns.name}</span>
    <span>{text.import.columns.region}</span>
    <span class="n">{text.import.columns.size}</span>
    <span>{text.import.columns.status}</span>
  </div>
  {#if games.length}
    <div
      bind:this={list}
      class="list"
      role="listbox"
      tabindex="0"
      aria-multiselectable="true"
      aria-label={text.import.views.games}
      aria-activedescendant="{id}-{active}"
      {onkeydown}
    >
      <VirtualRows
        bind:this={rows}
        total={games.length}
        rowHeight={ROW}
        bind:scrollTop
        onview={() => {}}
      >
        {#snippet row(i)}
          {const game = $derived(games[i]!)}
          {const on = $derived(wizard.isTicked(game.id))}
          <!-- svelte-ignore a11y_click_events_have_key_events -->
          <div
            id="{id}-{i}"
            role="option"
            tabindex="-1"
            aria-selected={on}
            aria-setsize={games.length}
            aria-posinset={i + 1}
            class={['tr', { active: i === active, on }]}
            onclick={(event) => {
              toggle(i, event.shiftKey)
              list?.focus({ preventScroll: true })
            }}
          >
            <span class="box">
              {#if on}<Icon name="check" size={12} />{/if}
            </span>
            <SystemMark
              system={names.get(game.group)?.system ?? game.group}
              name={names.get(game.group)?.name}
            />
            <b class="ellipsis" title={game.title}>{game.title}</b>
            <span class="muted ellipsis">{game.region ?? ''}</span>
            <span class="n muted">{game.bytes ? bytes(game.bytes) : ''}</span>
            <span class={['status', game.status]}>
              {#if game.status === 'in_vault'}<Icon name="verified" size={15} />{/if}
              {#if game.status === 'familiar'}<Icon name="changed" size={15} />{/if}
              {text.import.status[game.status]}
            </span>
          </div>
        {/snippet}
      </VirtualRows>
    </div>
  {:else}
    <p class="empty">{text.import.noMatch}</p>
  {/if}
</div>
<p class="note">{text.import.shown(games.length)}</p>

<style>
  .table {
    display: flex;
    flex-direction: column;
    flex: 1 1 200px;
    min-height: 200px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--raised);
    overflow: hidden;
  }
  .tr {
    display: grid;
    grid-template-columns: 18px 62px minmax(0, 1fr) 80px 80px 110px;
    gap: 12px;
    align-items: center;
    height: 40px;
    padding: 0 14px;
    border-bottom: 1px solid var(--line);
  }
  .th {
    flex: none;
    height: 34px;
    background: var(--bar);
    color: var(--muted);
    font-size: 12px;
  }
  .list {
    flex: 1;
    display: flex;
    min-height: 0;
  }
  .list:focus-visible {
    outline-offset: -2px;
  }
  .list:focus-visible .active {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  [role='option'] {
    cursor: pointer;
  }
  [role='option']:not(.on):hover {
    background: var(--bar);
  }
  .on {
    background: var(--tint);
  }
  b {
    font-weight: 550;
  }
  .n {
    text-align: right;
  }
  .box {
    display: grid;
    place-items: center;
    width: 16px;
    height: 16px;
    border: 1px solid var(--muted);
    border-radius: 4px;
  }
  .on .box {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent);
  }
  .status {
    display: flex;
    gap: 6px;
    align-items: center;
    color: var(--muted);
  }
  .status.in_vault {
    color: var(--good);
  }
  .status.familiar {
    color: var(--warn);
  }
  .empty {
    padding: 40px;
    text-align: center;
  }
  @media (max-width: 760px) {
    .tr {
      grid-template-columns: 18px 56px minmax(0, 1fr) 92px;
    }
    .tr > :nth-child(4),
    .tr > :nth-child(5) {
      display: none;
    }
  }
</style>
