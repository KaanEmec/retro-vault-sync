<script lang="ts">
  import { text } from '../../lib/text'
  import Button from '../../parts/Button.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Tick from '../../parts/Tick.svelte'
  import VirtualRows from '../../parts/VirtualRows.svelte'
  import { systemOf, typeName, type Row, type SortKey } from './rows'

  interface Props {
    rows: Row[]
    /** Keys of the ticked lines. */
    picked: Set<string>
    sort: SortKey
    descending: boolean
    onpick: (picked: Set<string>) => void
    onsort: (key: SortKey) => void
    onopen: (row: Row) => void
    onignore: (row: Row) => void
  }
  let { rows, picked, sort, descending, onpick, onsort, onopen, onignore }: Props = $props()
  const t = text.attention
  let width = $state(0)
  const stacked = $derived(width > 0 && width < 790)
  const compact = $derived(width > 0 && width < 540)
  const rowHeight = $derived(stacked ? 48 : 34)
  const columns = Object.keys(t.sort) as SortKey[]

  let scrollTop = $state(0)
  /** The line that was ticked last, where Shift begins. */
  let from = 0
  const ticked = $derived(rows.filter((row) => picked.has(row.key)).length)

  function tick(index: number, on: boolean, range: boolean) {
    const [first, last] = range ? [Math.min(from, index), Math.max(from, index)] : [index, index]
    from = index
    const next = new Set(picked)
    for (const { key } of rows.slice(first, last + 1)) {
      if (on) next.add(key)
      else next.delete(key)
    }
    onpick(next)
  }

  const action = (row: Row) =>
    row.type === 'missing' ? t.locate : row.type === 'changed' ? t.compare : t.review
</script>

<div
  class={['table', { reduced: width < 1000, stacked, compact }]}
  bind:clientWidth={width}
  role="table"
  aria-label={t.list}
  aria-rowcount={rows.length + 1}
  style:--all="{rows.length * rowHeight + 36}px"
>
  <div class="row head" role="row" aria-rowindex="1">
    <span role="columnheader">
      <Tick
        bare
        label={t.selectAll}
        checked={ticked > 0 && ticked === rows.length}
        partly={ticked > 0 && ticked < rows.length}
        ontick={(on) => onpick(new Set(on ? rows.map((row) => row.key) : []))}
      />
    </span>
    {#each columns as key (key)}
      <span
        role="columnheader"
        class={key}
        aria-sort={sort === key ? (descending ? 'descending' : 'ascending') : undefined}
      >
        <button type="button" class={{ active: sort === key }} onclick={() => onsort(key)}>
          {t.sort[key]}{#if sort === key}<Icon name={descending ? 'down' : 'up'} size={12} />{/if}
        </button>
      </span>
    {/each}
    <span role="columnheader">{t.answerColumn}</span>
  </div>
  <div class="body" role="rowgroup">
    <VirtualRows total={rows.length} {rowHeight} bind:scrollTop onview={() => {}}>
      {#snippet row(index: number)}
        {const line = $derived(rows[index])}
        {#if line}
          <div
            class={['row', { ticked: picked.has(line.key), ignored: line.ignored }]}
            role="row"
            aria-rowindex={index + 2}
            aria-label={line.name}
            style:height="{rowHeight}px"
          >
            <span role="cell">
              <Tick
                bare
                label={t.select(line.name)}
                checked={picked.has(line.key)}
                ontick={(on, range) => tick(index, on, range)}
              />
            </span>
            <b role="cell" class="name ellipsis" title={line.name}>
              {line.name}
              {#if stacked}
                {const context = $derived(
                  [systemOf(line), compact && typeName(line.type), line.detail, line.source]
                    .filter(Boolean)
                    .join(' · '),
                )}
                <small class="ellipsis" title={context}>{context}</small>
              {/if}
            </b>
            <span role="cell" class="type ellipsis {line.type}">{typeName(line.type)}</span>
            <span role="cell" class="system ellipsis">{systemOf(line)}</span>
            <span role="cell" class="detail ellipsis" title={line.detail}>{line.detail}</span>
            <span role="cell" class="source ellipsis" title={line.source}>{line.source}</span>
            <span role="cell" class="answer">
              <Button kind="link" onclick={() => onopen(line)}>{action(line)}</Button>
              <Button kind="link" onclick={() => onignore(line)}>
                {line.ignored ? t.restore : t.ignore}
              </Button>
            </span>
          </div>
        {/if}
      {/snippet}
    </VirtualRows>
  </div>
</div>

<style>
  .table {
    /* As high as its lines, or what the window leaves. */
    flex: 0 1 var(--all);
    min-height: min(300px, var(--all));
    display: flex;
    flex-direction: column;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    overflow: hidden;
  }
  .body {
    flex: 1;
    display: flex;
  }
  .row {
    display: grid;
    grid-template-columns: 14px minmax(0, 1.3fr) 142px 120px minmax(0, 2fr) 120px 150px;
    align-items: center;
    column-gap: 12px;
    padding-inline: 11px;
    border-bottom: 1px solid color-mix(in srgb, var(--line) 72%, transparent);
    font-size: 12.5px;
  }
  .row:hover {
    background: var(--soft);
  }
  .row.ticked {
    background: var(--tint);
    box-shadow: inset 3px 0 var(--accent);
  }
  .row > :global(span) {
    color: var(--muted);
  }
  .row > span:first-child {
    display: flex;
  }
  .name {
    font-weight: 570;
  }
  .name small {
    display: block;
    font-weight: 400;
  }
  .row > .missing {
    color: var(--bad);
  }
  .row > .changed {
    color: var(--warn);
  }
  .ignored .name {
    font-weight: 430;
  }
  .answer {
    display: flex;
    justify-content: flex-end;
    gap: 12px;
    white-space: nowrap;
  }
  .table > .head {
    height: 34px;
    flex: none;
    background: var(--bar);
    font-size: 11.5px;
    /* The same room for a scroll bar as the rows below. */
    overflow: hidden;
    scrollbar-gutter: stable;
  }
  .head > span:last-child {
    text-align: right;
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
  /* Use the width left after the rail. Move context under the name on narrow tables. */
  .reduced .row {
    grid-template-columns: 14px minmax(0, 1.2fr) 142px 110px minmax(0, 1.6fr) 150px;
  }
  .reduced .row > .source,
  .stacked .row > :is(.system, .detail),
  .compact .row > .type {
    display: none;
  }
  .stacked .row {
    grid-template-columns: 14px minmax(0, 1fr) 132px 150px;
  }
  .compact .row {
    grid-template-columns: 14px minmax(0, 1fr) 150px;
    column-gap: 8px;
  }
</style>
