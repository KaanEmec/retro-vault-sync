<script lang="ts">
  import { app, type Layout } from '../../lib/app.svelte'
  import type { IconName } from '../../lib/icons'
  import { text } from '../../lib/text'
  import Icon from '../../parts/Icon.svelte'

  const layouts: [Layout, IconName][] = [
    ['inspector', 'inspector'],
    ['panel', 'panel'],
    ['grid', 'table'],
  ]
</script>

<div role="group" aria-label={text.vault.layout}>
  {#each layouts as [layout, icon] (layout)}
    <button
      type="button"
      aria-label={text.vault.layouts[layout]}
      title={text.vault.layouts[layout]}
      aria-pressed={app.layout === layout}
      onclick={() => app.setLayout(layout)}
    >
      <Icon name={icon} size={17} />
      {#if app.layout === layout}<span>{text.vault.layouts[layout]}</span>{/if}
    </button>
  {/each}
</div>

<style>
  div {
    display: flex;
    gap: 1px;
    margin-left: auto;
    padding: 2px;
    border-radius: calc(var(--radius) + 2px);
    background: var(--bar);
    border: 1px solid var(--line);
  }
  button {
    display: flex;
    align-items: center;
    gap: 6px;
    justify-content: center;
    min-height: var(--compact);
    padding: 3px 8px;
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
  }
  button[aria-pressed='true'] {
    color: var(--on-accent);
    background: var(--accent);
  }
  button[aria-pressed='true']:hover {
    background: var(--accent);
  }
  :global(:where(.w605)) span {
    display: none;
  }
</style>
