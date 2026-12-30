<script lang="ts">
  import type { Snippet } from 'svelte'
  import { bytes } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { ImportPlan } from '../../lib/types'
  import Progress from '../../parts/Progress.svelte'

  /** The bottom of every page: the space needed and free, then Back and one main button. */
  interface Props {
    /** Shows the space. */
    plan?: ImportPlan | null
    left?: Snippet
    children?: Snippet
  }
  let { plan, left, children }: Props = $props()
  const over = $derived(plan ? plan.neededBytes > plan.freeBytes : false)
</script>

<footer class="dock">
  {#if plan && plan.vaultPath}
    <div class={['room', { over }]}>
      <small>
        {over
          ? text.import.tooMuch(plan.neededBytes, plan.neededBytes - plan.freeBytes)
          : text.import.room(plan.neededBytes, plan.freeBytes)}
      </small>
      <Progress
        label={text.import.room(plan.neededBytes, plan.freeBytes)}
        value={plan.neededBytes}
        total={Math.max(1, plan.freeBytes)}
        tone={over ? 'bad' : 'accent'}
      />
    </div>
  {:else if plan}
    <small>{bytes(plan.neededBytes)}</small>
  {/if}
  {@render left?.()}
  <span class="push"></span>
  {@render children?.()}
</footer>

<style>
  .dock {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px 14px;
    min-height: 58px;
    padding: 10px var(--panel);
    background: var(--bar);
    border-top: 1px solid var(--line);
  }
  .room {
    display: grid;
    gap: 4px;
    width: 230px;
  }
  .over small {
    color: var(--bad);
  }
  .push {
    flex: 1;
  }
  .dock :global(.primary) {
    min-width: 104px;
  }
</style>
