<script lang="ts">
  /** A bar. Without a `total` it only shows that something is going on. */
  interface Props {
    label: string
    value: number
    total: number
    tone?: 'accent' | 'bad'
  }
  let { label, value, total, tone = 'accent' }: Props = $props()
  const percent = $derived(total > 0 ? Math.min(100, Math.floor((value / total) * 100)) : null)
</script>

<div
  class="bar"
  role="progressbar"
  aria-label={label}
  aria-valuemin="0"
  aria-valuemax="100"
  aria-valuenow={percent ?? undefined}
>
  <div class={[tone, { open: percent === null }]} style:width="{percent ?? 60}%"></div>
</div>

<style>
  .bar {
    height: 7px;
    border-radius: 5px;
    overflow: hidden;
    background: var(--soft);
  }
  .bar div {
    height: 100%;
    background: var(--accent);
  }
  .bar .bad {
    background: var(--bad);
  }
  .open {
    animation: sway 1.6s ease-in-out infinite alternate;
  }
  @keyframes sway {
    from {
      transform: translateX(-60%);
    }
    to {
      transform: translateX(110%);
    }
  }
</style>
