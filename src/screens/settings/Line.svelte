<script lang="ts">
  import type { Snippet } from 'svelte'
  import type { ComponentProps } from 'svelte'
  import Stamp from '../../parts/Stamp.svelte'

  /** One setting: what it is, one short line about it, and what can be done. */
  interface Props extends ComponentProps<typeof Stamp> {
    title: string
    text?: string
    /** The line says what just happened, so it is read aloud when it changes. */
    live?: boolean
    /** Buttons or a state on the right. */
    action?: Snippet
  }
  let { icon, tone, title, text, live = false, action }: Props = $props()
</script>

<div class="line">
  <Stamp {icon} {tone} />
  <div class="text">
    <b>{title}</b>
    {#if text}<small role={live ? 'status' : undefined}>{text}</small>{/if}
  </div>
  {#if action}<div class="action">{@render action()}</div>{/if}
</div>

<style>
  .line {
    display: flex;
    align-items: center;
    gap: 15px;
    min-height: 66px;
    padding: 12px 2px;
    border-bottom: 1px solid var(--line);
  }
  .line:first-of-type {
    border-top: 1px solid var(--line);
  }
  .text {
    flex: 1;
  }
  b {
    font-size: 14px;
  }
  small {
    display: block;
    margin-top: 3px;
    font-size: 12.5px;
  }
  .action {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: 6px;
    max-width: 55%;
  }
  @media (max-width: 640px) {
    .line {
      gap: 10px;
      min-height: 58px;
      padding-block: 9px;
    }
  }
</style>
