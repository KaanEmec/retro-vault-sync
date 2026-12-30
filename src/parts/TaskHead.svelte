<script lang="ts">
  import Icon from './Icon.svelte'

  /** The bar above Import and Export: the task and its steps. */
  let { title, steps, step }: { title: string; steps: string[]; step: number } = $props()
</script>

<div class="head">
  <h2>{title}</h2>
  <ol>
    {#each steps as name, i (name)}
      <li aria-current={i === step ? 'step' : undefined}>
        {#if i}<Icon name="next" />{/if}
        <i>
          {#if i < step}<Icon name="check" />{:else}{i + 1}{/if}
        </i>{name}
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
  [aria-current] {
    color: var(--text);
    font-weight: 620;
  }
  [aria-current] i {
    background: var(--accent);
    color: var(--on-accent);
  }
</style>
