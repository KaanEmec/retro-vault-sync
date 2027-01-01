<script lang="ts">
  import { text } from '../lib/text'

  /** `plain` is a second mark on a page, which is no heading. */
  let { plain = false }: { plain?: boolean } = $props()
</script>

<div>
  <svg viewBox="0 0 32 32" aria-hidden="true">
    <path fill="currentColor" d="M2 28 15 3l4 8-9 17zm13 0 7-13 8 13Z" />
    <circle cx="26" cy="6" r="4" fill="var(--sun)" />
  </svg>
  <svelte:element this={plain ? 'b' : 'h1'} class="title">{text.common.app}</svelte:element>
</div>

<style>
  div {
    display: flex;
    align-items: center;
    gap: 9px;
    white-space: nowrap;
  }
  svg {
    width: 28px;
    height: 28px;
    color: var(--accent);
    flex: none;
  }
  .title {
    font-size: 16px;
    font-weight: 700;
    letter-spacing: -0.045em;
  }
</style>
