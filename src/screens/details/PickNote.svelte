<script lang="ts">
  import { text } from '../../lib/text'
  import Button from '../../parts/Button.svelte'
  import Icon from '../../parts/Icon.svelte'
  import type { Picked } from './picked.svelte'

  /** What the last choice or removal did, or what Undo just did, with Undo while there is more to
   *  undo. The region stays in the page while empty, so that screen readers announce what
   *  appears. */
  let { picked, onundo }: { picked: Picked; onundo: () => void } = $props()
  const last = $derived(picked.last)
  const said = $derived(picked.undone || last?.said)
</script>

<div class={['note', { filled: said }]} role="status">
  {#if said}
    <Icon name={picked.undone ? 'undo' : 'check'} size={14} />
    <span>
      <b>{said}</b>
      {#if last?.detail && !picked.undone}<small>{last.detail}</small>{/if}
    </span>
    {#if last}
      <Button kind="link" icon="undo" aria-label={text.choose.undo(last.said)} onclick={onundo}>
        {text.common.undo}
      </Button>
    {/if}
  {/if}
</div>

<style>
  .filled {
    display: flex;
    align-items: flex-start;
    gap: 7px;
    margin-top: 8px;
    padding: 7px 9px;
    border-radius: 6px;
    font-size: 12px;
    background: var(--tint);
  }
  .filled > :global(svg) {
    flex: none;
    margin-top: 2px;
    color: var(--good);
  }
  span {
    margin-right: auto;
  }
  b {
    font-weight: 510;
  }
  small {
    display: block;
    color: var(--muted);
  }
</style>
