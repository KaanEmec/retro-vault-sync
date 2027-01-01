<script lang="ts">
  import { tick as rendered } from 'svelte'
  import { app } from '../../lib/app.svelte'
  import { bytes, titleWithVersion, versionOf } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { GameRow, MediaType, SortKey } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import GenreMark from '../../parts/GenreMark.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Status from '../../parts/Status.svelte'
  import SystemMark from '../../parts/SystemMark.svelte'
  import Tick from '../../parts/Tick.svelte'
  import VirtualRows from '../../parts/VirtualRows.svelte'
  import { list } from './list.svelte'
  import MediaLegend from './MediaLegend.svelte'
  import MediaMarks from './MediaMarks.svelte'

  interface Props {
    /** One system: a genre mark takes the place of the system. */
    single: boolean
    /** Every column and the media marks. Details open on demand. */
    wide: boolean
    label: string
    /** Details of the focused game, only from the wide grid. */
    onopen: (media?: MediaType) => void
  }
  let { single, wide, label, onopen }: Props = $props()

  let rows: ReturnType<typeof VirtualRows>
  let element: HTMLDivElement
  let first = $state(0)
  let last = $state(0)
  /** The focused game was reached with the keyboard or a link, so its row takes the focus. */
  let takesFocus = $state(false)
  let width = $state(0)
  /** In a narrow window the marks have their own line under the title. */
  const stacked = $derived(wide && width > 0 && width <= 605)
  const rowHeight = $derived((single ? 57 : 54) + (stacked ? 27 : 0))

  /** The heading and up to ten games: what the list keeps when the details are under it. */
  const pageHeight = $derived(36 + Math.min(10, list.total) * rowHeight)

  const inView = $derived.by(() => {
    const games: GameRow[] = []
    for (let i = first; i <= last; i++) {
      const row = list.row(i)
      if (row) games.push(row)
    }
    return games
  })
  const tickedInView = $derived(inView.filter((row) => app.selected.has(row.id)).length)

  /** Arrow keys, Page Up and Down, Home and End, and Space for the tick. */
  export function move(event: KeyboardEvent) {
    const page = Math.max(1, last - first)
    const steps: Record<string, number> = {
      ArrowDown: 1,
      ArrowUp: -1,
      PageDown: page,
      PageUp: -page,
      Home: -list.total,
      End: list.total,
    }
    const step = steps[event.key]
    if (step !== undefined) {
      event.preventDefault()
      list.focus(list.focused + step)
      rows.reveal(list.focused)
      takesFocus = true
    } else if (event.key === ' ' && element.contains(event.target as Node)) {
      const row = list.row(list.focused)
      if (!row || (event.target as Element).closest('button, input')) return
      event.preventDefault()
      void list.tick(list.focused, !app.selected.has(row.id), event.shiftKey)
    } else if (event.key === 'Enter' && wide && (event.target as Element).matches('.game')) {
      event.preventDefault()
      onopen()
    }
  }

  // A row that isn't loaded yet gets the focus as soon as it is there.
  $effect(() => {
    if (!takesFocus || !list.row(list.focused)) return
    takesFocus = false
    const row = `[aria-rowindex="${list.focused + 2}"]`
    const opens = list.sought && wide
    list.sought = false
    void rendered().then(() => {
      element.querySelector<HTMLElement>(row)?.focus()
      if (opens) onopen()
    })
  })
  $effect(() => {
    if (!list.sought) return
    rows.reveal(list.focused)
    takesFocus = true
  })

  // Another view or row height keeps the focused game in sight. Coming back keeps the position.
  let drawn = ''
  $effect(() => {
    const now = `${app.layout} ${rowHeight}`
    if (!width) return
    if (drawn && drawn !== now) void rendered().then(() => rows?.reveal(list.focused))
    drawn = now
  })

  function open(index: number, media?: MediaType) {
    list.focus(index)
    if (wide) onopen(media)
  }

  const spoken = (row: GameRow) =>
    [
      titleWithVersion(row),
      app.systemName(row.system),
      text.status.of(row.status, row.missingDisc, row.arcadeSet),
      row.favorite && text.vault.favorite,
    ]
      .filter(Boolean)
      .join(', ')
</script>

{#snippet sorter(key: SortKey)}
  {const active = $derived(list.sort === key)}
  <span
    role="columnheader"
    aria-sort={active ? (list.descending ? 'descending' : 'ascending') : undefined}
    class={key}
  >
    <button type="button" class={{ active }} onclick={() => list.sortBy(key)}>
      {text.vault.sort[key]}{#if active}<Icon
          name={list.descending ? 'down' : 'up'}
          size={12}
        />{/if}
    </button>
  </span>
{/snippet}

<div
  class={['table', { single, wide, stacked }]}
  role="grid"
  aria-label={label}
  aria-multiselectable="true"
  aria-rowcount={list.total + 1}
  bind:this={element}
  bind:clientWidth={width}
  style:--page="{pageHeight}px"
>
  <div class="row head" role="row" aria-rowindex="1">
    <span role="columnheader">
      <Tick
        bare
        label={text.vault.selectVisible}
        checked={tickedInView > 0 && tickedInView === inView.length}
        partly={tickedInView > 0 && tickedInView < inView.length}
        ontick={(ticked) => list.tickRows(first, last, ticked)}
      />
    </span>
    {#if single}<span role="columnheader">{text.vault.genre}</span>{:else}{@render sorter(
        'system',
      )}{/if}
    {@render sorter('title')}
    {@render sorter('region')}
    {@render sorter('bytes')}
    {@render sorter('status')}
    {#if wide}<span role="columnheader" class="marks">{text.vault.media}</span>{/if}
  </div>
  <VirtualRows
    bind:this={rows}
    total={list.total}
    {rowHeight}
    bind:scrollTop={list.scrollTop}
    onview={(from, to) => {
      first = from
      last = to
      void list.show(from, to)
    }}
  >
    {#snippet row(index: number)}
      {const game = $derived(list.row(index))}
      {const focused = $derived(index === list.focused)}
      {#if game}
        <!-- svelte-ignore a11y_click_events_have_key_events: the window handles keys, see move() -->
        <div
          class={['row game', { focused, ticked: app.selected.has(game.id) }]}
          role="row"
          aria-rowindex={index + 2}
          aria-selected={app.selected.has(game.id)}
          aria-current={focused ? 'true' : undefined}
          aria-label={spoken(game)}
          tabindex={focused ? 0 : -1}
          style:height="{rowHeight}px"
          onclick={() => open(index)}
        >
          <span role="gridcell" class="mark">
            <Tick
              bare
              tabindex={-1}
              label={text.vault.select(titleWithVersion(game))}
              checked={app.selected.has(game.id)}
              ontick={(ticked, range) => list.tick(index, ticked, range)}
            />
          </span>
          <span role="gridcell" class="mark">
            {#if single}
              <GenreMark genre={game.genre} />
            {:else}
              <SystemMark system={game.system} name={app.systemName(game.system)} />
            {/if}
          </span>
          <span role="gridcell">
            <span class="name">
              <b class="ellipsis" title={game.title}>{game.title}</b>
              {#if game.favorite}
                <i class="favorite" title={text.vault.favorite}>
                  <Icon name="star" size={12} filled />
                </i>
              {/if}
              {#if game.edited}
                <i title={text.vault.edited}><Icon name="edit" size={11} /></i>
              {/if}
            </span>
            {#if versionOf(game) || (!single && game.genre) || game.tags.length}
              <span class="under">
                {#if versionOf(game)}
                  <span class="version ellipsis" title={versionOf(game)}>{versionOf(game)}</span>
                {/if}
                {#if !single && game.genre}<span>{game.genre}</span>{/if}
                {#if game.tags.length}
                  <span class="tags ellipsis" title={game.tags.join(' · ')}>
                    <Icon name="tag" size={11} /><span class="ellipsis">
                      {game.tags.join(' · ')}
                    </span>
                  </span>
                {/if}
              </span>
            {/if}
          </span>
          <span role="gridcell" class="region ellipsis">{game.region ?? text.common.unknown}</span>
          <span role="gridcell" class="bytes">{game.bytes ? bytes(game.bytes) : '—'}</span>
          <span role="gridcell" class="mark">
            <Status status={game.status} missingDisc={game.missingDisc} set={game.arcadeSet} />
          </span>
          {#if wide}
            <span role="gridcell" class="marks">
              <MediaMarks
                {game}
                tabindex={focused ? 0 : -1}
                onopen={(media) => open(index, media)}
              />
            </span>
          {/if}
        </div>
      {:else}
        <div class="row" aria-hidden="true" style:height="{rowHeight}px"></div>
      {/if}
    {/snippet}
  </VirtualRows>
</div>
<div class="foot">
  <Button kind="link" onclick={() => list.tickAll()}>{text.vault.selectAll(list.total)}</Button>
  {#if wide}<MediaLegend />{/if}
  <span>{text.vault.range(first + 1, last + 1, list.total)}</span>
</div>

<style>
  .table {
    --columns: 58px minmax(0, 1fr) 11% 13% 108px;
    flex: 1;
    display: flex;
    flex-direction: column;
    min-height: 160px;
  }
  .single {
    --columns: 112px minmax(0, 1fr) 11% 13% 108px;
  }
  .row {
    display: grid;
    grid-template-columns: 14px var(--columns);
    align-items: center;
    column-gap: 12px;
    height: 54px;
    padding-inline: var(--pad);
    border-bottom: 1px solid color-mix(in srgb, var(--line) 72%, transparent);
  }
  .single .row {
    height: 57px;
  }
  .table .head {
    height: 36px;
    flex: none;
    background: var(--bar);
    border-block: 1px solid var(--line);
    color: var(--muted);
    font-size: 11.5px;
    /* The same room for a scroll bar as the rows below. */
    overflow: hidden;
    scrollbar-gutter: stable;
  }
  .head span {
    display: flex;
    align-items: center;
  }
  .head button {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-weight: 500;
  }
  .head .active {
    color: var(--text);
  }
  .game {
    cursor: pointer;
  }
  .game:hover,
  .ticked {
    background: var(--soft);
  }
  .table .focused {
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--accent) 15%, var(--bg)),
      var(--tint)
    );
    box-shadow: inset 3px 0 var(--accent);
  }
  .game:focus-visible {
    outline-offset: -2px;
  }
  .game > span {
    overflow: hidden;
  }
  .game > .marks {
    overflow: visible;
  }
  .game > :is(.mark, .marks) {
    display: flex;
    align-items: center;
  }
  .name {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 14px;
    font-weight: 570;
    letter-spacing: -0.016em;
    line-height: 1.3;
  }
  .name b {
    font-weight: inherit;
  }
  .focused .name {
    color: var(--accent);
    font-weight: 625;
  }
  .name i {
    color: var(--muted);
  }
  .name .favorite {
    color: var(--warn);
  }
  .under {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 3px;
    color: var(--muted);
    font-size: 11.5px;
    font-weight: 430;
    line-height: 1.35;
    white-space: nowrap;
  }
  .focused .under {
    color: color-mix(in srgb, var(--muted) 60%, var(--text));
  }
  .under > span {
    flex: none;
  }
  /* What tells two games apart keeps its room longer than the tags. */
  .under > .version {
    flex: 0 1 auto;
  }
  .under > .tags {
    flex: 0 99999 auto;
    min-width: 24px;
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .region,
  .bytes {
    font-size: 12px;
    color: var(--muted);
  }
  .bytes {
    text-align: right;
    justify-content: flex-end;
    padding-right: 9px;
    white-space: nowrap;
  }
  .head :is(.region, .bytes) {
    font-size: inherit;
  }
  .foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px;
    padding: 8px var(--pad);
    border-top: 1px solid var(--line);
    color: var(--muted);
    font-size: 12px;
  }

  .wide {
    --columns: 58px minmax(0, 1fr) 10% 11% 108px 150px;
  }
  .wide.single {
    --columns: 112px minmax(0, 1fr) 10% 11% 108px 150px;
  }
  .marks {
    display: flex;
    align-items: center;
    gap: 2px;
  }
  .head .marks {
    padding-left: 6px;
  }
  .stacked .row {
    grid-template-rows: minmax(0, 1fr) 27px;
  }
  .stacked .head {
    grid-template-rows: none;
  }
  .stacked .game .marks {
    grid-column: 2 / -1;
    align-self: start;
  }
  .stacked .head .marks {
    display: none;
  }

  /* Less important columns go first. Title and status always stay. */
  :global(:where(.w645)) .table {
    min-height: 280px;
    --columns: 55px minmax(0, 1fr) 70px 104px;
  }
  :global(:where(.w645)) .single {
    --columns: 103px minmax(0, 1fr) 66px 104px;
  }
  :global(:where(.w645)) .row {
    column-gap: 9px;
    padding-inline: 13px;
  }
  :global(:where(.w645)) .region {
    display: none !important;
  }
  @media (max-width: 675px) {
    .table {
      min-height: var(--page);
    }
  }
  :global(:where(.w521)) .table {
    --columns: 53px minmax(0, 1fr) 98px;
  }
  :global(:where(.w521)) .single {
    --columns: 101px minmax(0, 1fr) 98px;
  }
  :global(:where(.w521)) .bytes {
    display: none !important;
  }
  :global(:where(.w405)) .table {
    --columns: 51px minmax(0, 1fr) 87px;
  }
  :global(:where(.w405)) .single {
    --columns: 84px minmax(0, 1fr) 82px;
  }
  :global(:where(.w405)) .row {
    column-gap: 6px;
    padding-inline: 9px;
  }
  :global(:where(.w405)) .name {
    font-size: 12.5px;
  }
  :global(:where(.w848)) .wide {
    --columns: 57px minmax(0, 1fr) 71px 104px 150px;
  }
  :global(:where(.w848)) .wide.single {
    --columns: 103px minmax(0, 1fr) 68px 98px 150px;
  }
  :global(:where(.w848)) .wide .row {
    column-gap: 8px;
  }
  :global(:where(.w848)) .wide .region {
    display: none;
  }
  :global(:where(.w728)) .wide {
    --columns: 53px minmax(0, 1fr) 100px 130px;
  }
  :global(:where(.w728)) .wide.single {
    --columns: 100px minmax(0, 1fr) 99px 130px;
  }
  :global(:where(.w728)) .wide .bytes {
    display: none;
  }
  :global(:where(.w728)) .marks {
    gap: 0;
  }
  :global(:where(.w605)) .wide {
    --columns: 53px minmax(0, 1fr) 98px;
  }
  :global(:where(.w605)) .wide.single {
    --columns: 101px minmax(0, 1fr) 98px;
  }
  :global(:where(.w405)) .wide {
    --columns: 51px minmax(0, 1fr) 87px;
  }
  :global(:where(.w405)) .wide.single {
    --columns: 84px minmax(0, 1fr) 82px;
  }
</style>
