<script lang="ts">
  import { untrack, type Snippet } from 'svelte'

  /** Draws only the rows in view, however many there are. All rows have the same height. */
  interface Props {
    total: number
    rowHeight: number
    /** Kept by the parent, so that a list can return to its place. */
    scrollTop: number
    /** The row the person is on. It stays in view when the list gets shorter. */
    current?: number
    /** First and last row in view. */
    onview: (first: number, last: number) => void
    row: Snippet<[index: number]>
  }
  let { total, rowHeight, scrollTop = $bindable(), current, onview, row }: Props = $props()

  /** Rows drawn above and below the view, so that quick scrolling shows no gap. */
  const SPARE = 12
  let element: HTMLDivElement
  let height = $state(0)

  const top = $derived(Math.min(scrollTop, Math.max(0, total * rowHeight - height)))
  const first = $derived(Math.floor(top / rowHeight))
  const last = $derived(
    Math.min(total - 1, Math.floor((top + Math.max(0, height - 1)) / rowHeight)),
  )
  const from = $derived(Math.max(0, first - SPARE))
  const until = $derived(Math.min(total, last + 1 + SPARE))

  $effect(() => {
    const view = [first, last] as const
    untrack(() => onview(...view))
  })
  $effect(() => {
    void total
    if (Math.abs(element.scrollTop - top) > 1) element.scrollTop = top
  })

  let tall = 0
  $effect(() => {
    const before = tall
    tall = height
    if (tall >= before) return
    untrack(() => {
      if (current === undefined) return
      const start = current * rowHeight
      // One that the person scrolled away from stays away.
      if (start < scrollTop + before && start + rowHeight > scrollTop) reveal(current)
    })
  })

  function follow() {
    // The last scroll event can come after the list was left. Its position must survive.
    if (element?.isConnected) scrollTop = element.scrollTop
  }

  /** Scrolls just enough to show a row. */
  export function reveal(index: number) {
    const start = index * rowHeight
    // Measured now, because the list may just have changed its size.
    const height = element.clientHeight
    if (start < scrollTop) scrollTop = start
    else if (start + rowHeight > scrollTop + height) scrollTop = start + rowHeight - height
  }
</script>

<div
  class="scroller"
  role="presentation"
  bind:this={element}
  bind:clientHeight={height}
  onscroll={follow}
>
  <div class="all" role="presentation" style:height="{total * rowHeight}px">
    <div class="drawn" role="presentation" style:top="{from * rowHeight}px">
      {#each { length: Math.max(0, until - from) } as _, i (from + i)}
        {@render row(from + i)}
      {/each}
    </div>
  </div>
</div>

<style>
  .scroller {
    flex: 1 1 0;
    overflow-y: auto;
    scrollbar-gutter: stable;
    /* Focusable rows inside make it reachable without its own tab stop. */
    contain: strict;
  }
  .all {
    position: relative;
    overflow: hidden;
  }
  .drawn {
    position: absolute;
    inset-inline: 0;
  }
</style>
