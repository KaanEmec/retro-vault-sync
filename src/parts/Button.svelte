<script lang="ts">
  import type { HTMLButtonAttributes } from 'svelte/elements'
  import type { IconName } from '../lib/icons'
  import Icon from './Icon.svelte'

  interface Props extends HTMLButtonAttributes {
    /** `edge` has a border, `plain` has none, `link` is a line of text, `icon` is a square. */
    kind?: 'edge' | 'primary' | 'plain' | 'link' | 'icon'
    icon?: IconName
    /** Says what an `icon` button does. */
    label?: string
  }
  let { kind = 'edge', icon, label, children, ...rest }: Props = $props()
</script>

<button type="button" class={kind} aria-label={label} title={label} {...rest}>
  {#if icon}<Icon name={icon} />{/if}
  {@render children?.()}
</button>

<style>
  button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
  }
  .edge,
  .primary,
  .plain {
    min-height: var(--control);
    padding: 5px 11px;
    border: 1px solid transparent;
  }
  .edge {
    background: var(--raised);
    border-color: var(--line);
    box-shadow: 0 1px 2px #0000000b;
  }
  .edge[aria-pressed='true'],
  .edge[aria-expanded='true'] {
    background: var(--tint);
    border-color: currentColor;
    color: var(--accent);
  }
  .primary {
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 620;
    box-shadow: 0 1px 2px #0000000b;
  }
  .primary:not(:disabled):hover {
    background: color-mix(in srgb, var(--accent) 87%, var(--text));
  }
  .link {
    padding: 4px 2px;
    font-size: 12px;
    color: var(--accent);
  }
  .icon {
    width: var(--compact);
    height: var(--compact);
    color: var(--muted);
    flex: none;
  }
  @media (pointer: coarse) {
    .icon {
      min-height: 40px;
    }
  }
</style>
