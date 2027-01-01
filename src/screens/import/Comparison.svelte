<script lang="ts">
  import type { Snippet } from 'svelte'

  /** Both match and field reviews can move on without a click in the list. */
  interface Props {
    label: string
    at: number
    items: Snippet
    children: Snippet
  }
  let { label, at, items, children }: Props = $props()
  let nav: HTMLElement
  let detail: HTMLElement

  $effect(() => {
    void at
    const current = nav.querySelector<HTMLElement>('[aria-current]')
    if (current) {
      const top = current.offsetTop
      const bottom = top + current.offsetHeight
      if (top < nav.scrollTop) nav.scrollTop = top
      else if (bottom > nav.scrollTop + nav.clientHeight) nav.scrollTop = bottom - nav.clientHeight
    }
    detail.scrollTop = 0
  })
</script>

<div class="panes">
  <nav aria-label={label} bind:this={nav}>{@render items()}</nav>
  <div class="detail" bind:this={detail}>{@render children()}</div>
</div>

<style>
  .panes {
    display: grid;
    grid-template-columns: clamp(175px, 23%, 230px) minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr);
    flex: 1;
    min-height: 210px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--raised);
    overflow: hidden;
  }
  nav {
    position: relative;
    padding: 4px;
    overflow: auto;
    background: var(--bar);
    border-right: 1px solid var(--line);
  }
  nav :global(button) {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-height: var(--control);
    padding: 3px 9px;
    text-align: left;
  }
  nav :global(button > span) {
    flex: 1;
  }
  nav :global([aria-current]) {
    background: var(--tint);
    color: var(--accent);
    font-weight: 600;
    box-shadow: inset 3px 0 var(--accent);
  }
  .detail {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: var(--pad);
    overflow: auto;
  }
  @media (max-width: 760px) {
    .panes {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: auto minmax(0, 1fr);
    }
    nav {
      max-height: calc(2 * var(--control) + 9px);
      border-right: 0;
      border-bottom: 1px solid var(--line);
    }
  }
  @media (max-height: 480px) {
    .panes {
      flex: none;
      grid-template-rows: auto;
    }
    .detail {
      overflow: visible;
    }
  }
  @media (max-height: 480px) and (min-width: 761px) {
    nav {
      max-height: 210px;
    }
  }
</style>
