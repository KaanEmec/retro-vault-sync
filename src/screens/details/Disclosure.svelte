<script lang="ts">
  import { tick } from 'svelte'
  import type { Snippet } from 'svelte'
  import type { IconName } from '../../lib/icons'
  import Icon from '../../parts/Icon.svelte'

  /** A line that shows more under itself. */
  interface Props {
    icon?: IconName
    label: string
    children: Snippet
  }
  let { icon, label, children }: Props = $props()
  let open = $state(false)
  let button: HTMLButtonElement

  export async function reveal() {
    open = true
    await tick()
    button?.focus({ preventScroll: true })
    button?.scrollIntoView?.({ block: 'start' })
  }
</script>

<button bind:this={button} type="button" aria-expanded={open} onclick={() => (open = !open)}>
  {#if icon}<Icon name={icon} size={15} />{/if}
  <span>{label}</span>
  <Icon name={open ? 'down' : 'next'} size={15} />
</button>
{#if open}<div>{@render children()}</div>{/if}

<style>
  button {
    display: flex;
    align-items: center;
    gap: 7px;
    width: 100%;
    min-height: 36px;
    font-size: 13px;
    font-weight: 560;
    text-align: left;
  }
  span {
    flex: 1;
  }
  button :global(svg) {
    color: var(--muted);
  }
  button[aria-expanded='true'] {
    color: var(--accent);
  }
  div {
    padding-bottom: 13px;
  }
</style>
