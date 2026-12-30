<script lang="ts">
  import type { Snippet } from 'svelte'
  import type { IconName } from '../lib/icons'
  import Icon from './Icon.svelte'

  /** One line of a list that opens or chooses something. */
  interface Props {
    icon?: IconName
    title: string
    text?: string
    /** Set for a choice in a list, left out for a row that leads somewhere. */
    chosen?: boolean
    disabled?: boolean
    /** Right side. An arrow when left out. */
    end?: Snippet
    onclick: () => void
  }
  let { icon, title, text, chosen, disabled, end, onclick }: Props = $props()
</script>

<button type="button" aria-pressed={chosen} {disabled} {onclick}>
  {#if icon}<Icon name={icon} size={21} />{/if}
  <span class="text">
    <b>{title}</b>
    {#if text}<small>{text}</small>{/if}
  </span>
  {#if end}{@render end()}{:else}<Icon name="next" />{/if}
</button>

<style>
  button {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 12px;
    width: 100%;
    min-height: 62px;
    padding: 13px 10px;
    border: 1px solid transparent;
    border-bottom-color: var(--line);
    border-radius: 0;
    text-align: left;
  }
  button:hover,
  button[aria-pressed='true'] {
    border-radius: 9px;
  }
  button[aria-pressed='true'] {
    background: var(--tint);
    border-color: color-mix(in srgb, var(--accent) 42%, transparent);
    /* The chosen one is known by a bar too, not only by its colour. */
    box-shadow: inset 3px 0 var(--accent);
  }
  button > :global(svg) {
    color: var(--muted);
  }
  button[aria-pressed='true'] > :global(svg:first-child) {
    color: var(--accent);
  }
  .text {
    flex: 1;
    min-width: 105px;
  }
  b {
    font-size: 13.5px;
    font-weight: 580;
  }
  small {
    display: block;
    font-weight: 400;
    margin-top: 4px;
  }
</style>
