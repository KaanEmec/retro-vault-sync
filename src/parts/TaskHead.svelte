<script lang="ts">
  import { text } from '../lib/text'
  import Icon from './Icon.svelte'

  /** The bar above Import and Export: the task and its steps. `onstep` lets earlier steps be
   *  opened again. */
  interface Props {
    title: string
    steps: string[]
    step: number
    onstep?: (step: number) => void
  }
  let { title, steps, step, onstep }: Props = $props()
</script>

<div class="head">
  <h2>{title}</h2>
  <ol aria-label={text.common.steps}>
    {#each steps as name, i (name)}
      <li aria-current={i === step ? 'step' : undefined}>
        {#if i}<Icon name="next" />{/if}
        {#if onstep && i < step}
          <button type="button" onclick={() => onstep(i)}>
            <i><Icon name="check" /></i>{name}
          </button>
        {:else}
          <i>
            {#if i < step}<Icon name="check" />{:else}{i + 1}{/if}
          </i>{name}
        {/if}
      </li>
    {/each}
  </ol>
</div>

<style>
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px;
    padding: 12px var(--panel);
    background: var(--bar);
    border-bottom: 1px solid var(--line);
  }
  h2 {
    font-size: 16px;
    letter-spacing: -0.025em;
  }
  ol,
  li,
  button,
  i {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--muted);
    font-size: 12px;
  }
  ol {
    flex-wrap: wrap;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li > :global(svg) {
    margin: 0 5px;
  }
  i {
    justify-content: center;
    width: 23px;
    height: 23px;
    background: var(--soft);
    border-radius: 50%;
    font-weight: 640;
    font-style: normal;
  }
  button {
    padding: 3px 6px 3px 0;
  }
  button:hover {
    color: var(--accent);
  }
  [aria-current] {
    color: var(--text);
    font-weight: 620;
  }
  [aria-current] i {
    background: var(--accent);
    color: var(--on-accent);
  }
</style>
