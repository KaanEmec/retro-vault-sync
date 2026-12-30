<script lang="ts">
  import type { Snippet } from 'svelte'
  import type { IconName } from '../../lib/icons'
  import Icon from '../../parts/Icon.svelte'

  /** One line of a list in the wizard: what it is on the left, numbers and controls on the right. */
  interface Props {
    icon?: IconName
    tone?: 'good' | 'warn' | 'bad' | 'info'
    title: string
    text?: string
    end?: Snippet
    /** More under the text. */
    children?: Snippet
  }
  let { icon, tone, title, text, end, children }: Props = $props()
</script>

<div class="line-row">
  {#if icon}<span class={['mark', tone]}><Icon name={icon} /></span>{/if}
  <span class="grow">
    <b>{title}</b>
    {#if text}<small>{text}</small>{/if}
    {@render children?.()}
  </span>
  {#if end}<span class="end">{@render end()}</span>{/if}
</div>

<style>
  .line-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px 13px;
    min-height: 50px;
    padding: 9px 14px;
  }
  .mark {
    display: flex;
    color: var(--muted);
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
  .info {
    color: var(--info);
  }
  .grow {
    flex: 1 1 200px;
  }
  b,
  small {
    display: block;
  }
  b {
    font-weight: 580;
  }
  .end {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px 12px;
    color: var(--muted);
  }
</style>
