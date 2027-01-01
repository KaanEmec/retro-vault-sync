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
      <Icon name={icon} />
    </button>
  {/each}
</div>

<style>
  div {
    display: flex;
    gap: 2px;
    margin-left: auto;
    padding: 2px;
    border-radius: calc(var(--radius) + 2px);
    background: var(--soft);
  }
  button {
    display: grid;
    place-items: center;
    min-height: var(--compact);
    padding: 3px 8px;
    border: 1px solid transparent;
    color: var(--muted);
  }
  button[aria-pressed='true'] {
    color: var(--accent);
    background: var(--raised);
    border-color: var(--line);
    box-shadow: 0 1px 3px #1112;
  }
</style>
