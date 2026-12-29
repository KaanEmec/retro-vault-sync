<script lang="ts">
  import { text } from '../../lib/text'
  import Icon from '../../parts/Icon.svelte'
</script>

<div>
  <span class="present"><Icon name="video" size={14} filled />{text.vault.present}</span>
  <span class="missing"><Icon name="video" size={14} />{text.vault.missing}</span>
</div>

<style>
  div {
    display: flex;
    gap: 16px;
    font-size: 11px;
  }
  span {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .present :global(svg) {
    color: var(--present);
    fill-opacity: 0.48;
  }
  .missing :global(svg) {
    color: var(--absent);
    stroke-dasharray: 3.3 2.5;
  }
</style>
