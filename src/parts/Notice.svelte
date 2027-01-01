<script lang="ts">
  import type { Snippet } from 'svelte'
  import type { IconName } from '../lib/icons'
  import Icon from './Icon.svelte'

  interface Props {
    icon: IconName
    title: string
    text?: string
    tone?: 'plain' | 'good' | 'warn' | 'bad'
    /** `alert` is read aloud at once. Use it for problems that just happened. */
    role?: 'alert' | 'status'
    /** Buttons on the right. */
    action?: Snippet
    /** More under the text. */
    children?: Snippet
  }
  let { icon, title, text, tone = 'plain', role, action, children }: Props = $props()
</script>

<div class="notice {tone}" {role}>
  <Icon name={icon} />
  <div>
    <b>{title}</b>
    {#if text}<p>{text}</p>{/if}
    {@render children?.()}
  </div>
  {@render action?.()}
</div>

<style>
  .notice {
    display: flex;
    align-items: flex-start;
    flex-wrap: wrap;
    gap: 10px;
    margin: 14px 0;
    padding: 11px 13px;
    border-radius: var(--radius);
    color: var(--accent);
    background: color-mix(in srgb, currentColor 7%, var(--bg));
  }
  .good {
    color: var(--good);
  }
  .warn {
    color: var(--warn);
  }
  .bad {
    color: var(--bad);
  }
  .notice > :global(svg) {
    margin-top: 1px;
  }
  .notice > div {
    flex: 1;
    min-width: min(145px, 100%);
  }
  p {
    font-size: 12.5px;
    margin-top: 3px;
    line-height: 1.45;
  }
</style>
