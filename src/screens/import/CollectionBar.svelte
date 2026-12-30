<script lang="ts">
  import { number } from '../../lib/format'

  /** The whole collection as one line. Its parts light up or fade with each answer. */
  interface Part {
    count: number
    tone: 'new' | 'own' | 'look' | 'none'
    label: string
    /** `off` is left out, `maybe` may come along. */
    state?: 'off' | 'maybe'
  }
  let { parts }: { parts: Part[] } = $props()
  const shown = $derived(parts.filter((part) => part.count > 0))
</script>

<div class="split-bar">
  <div class="bar" aria-hidden="true">
    {#each shown as part (part.label)}
      <i class={[part.tone, part.state]} style:flex="{part.count} 1 14px"></i>
    {/each}
  </div>
  <ul>
    {#each shown as part (part.label)}
      <li class={part.state}><i class={part.tone}></i>{part.label} <b>{number(part.count)}</b></li>
    {/each}
  </ul>
</div>

<style>
  .bar {
    display: flex;
    gap: 2px;
    height: 14px;
    border-radius: 5px;
    overflow: hidden;
  }
  i {
    background: var(--tone);
    transition:
      opacity 0.25s,
      flex 0.3s;
  }
  .new {
    --tone: var(--accent);
  }
  .own {
    --tone: var(--good);
  }
  .look {
    --tone: var(--warn);
  }
  .none {
    --tone: var(--field);
  }
  .bar .off {
    background: var(--soft);
  }
  .bar .maybe {
    opacity: 0.35;
  }
  ul {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 22px;
    margin: 8px 0 0;
    padding: 0;
    list-style: none;
    color: var(--muted);
    font-size: 12.5px;
  }
  li {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  li i {
    width: 9px;
    height: 9px;
    border-radius: 3px;
  }
  li b {
    color: var(--text);
  }
  li.off {
    opacity: 0.6;
  }
  li.off i {
    background: var(--field);
  }
</style>
