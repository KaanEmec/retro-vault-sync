<script lang="ts">
  import type { Snippet } from 'svelte'
  import type { IconName } from '../../lib/icons'
  import Icon from '../../parts/Icon.svelte'

  /** A short state beside a name. */
  let {
    icon,
    plain = false,
    children,
  }: { icon?: IconName; plain?: boolean; children: Snippet } = $props()
</script>

<span class={{ plain }}>
  {#if icon}<Icon name={icon} size={14} />{/if}{@render children()}
</span>

<style>
  span {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 4px 8px;
    border-radius: 5px;
    font-size: 12px;
    font-weight: 570;
    color: var(--accent);
    background: var(--tint);
  }
  .plain {
    color: var(--muted);
    background: var(--soft);
  }
</style>
