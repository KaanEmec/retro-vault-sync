<script lang="ts">
  import type { Snippet } from 'svelte'

  /** The dark panel at the top of a page, in the colours of the window's top bar. */
  let { children }: { children: Snippet } = $props()
</script>

<div class="band">{@render children()}</div>

<style>
  .band {
    --accent: #75efd2;
    --sun: #ffa365;
    --text: #f3f9ff;
    --muted: #c6d7e8;
    --line: #ffffff40;
    --raised: #ffffff0c;
    --soft: #ffffff20;
    position: relative;
    isolation: isolate;
    overflow: hidden;
    padding: 22px 24px;
    border-radius: 12px;
    color: var(--text);
    background: linear-gradient(115deg, #19394b, #14243a 70%);
  }
  .band::before {
    content: '';
    position: absolute;
    z-index: -1;
    right: -16px;
    top: -50px;
    width: 260px;
    height: 178px;
    opacity: 0.13;
    transform: skew(-28deg);
    background: repeating-linear-gradient(90deg, transparent 0 9px, #89dfeb 9px 11px);
    mask-image: linear-gradient(0deg, transparent, #000);
  }
  @media (max-width: 640px) {
    .band {
      padding: 16px;
    }
  }
</style>
