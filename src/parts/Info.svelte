<script lang="ts">
  import type { Snippet } from 'svelte'

  /** A name on the left and its value on the right. */
  let { name, value, children }: { name: string; value?: string; children?: Snippet } = $props()
</script>

<div>
  <small>{name}</small>
  <span>
    {#if children}{@render children()}{:else}{value}{/if}
  </span>
</div>

<style>
  div {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px;
    margin: 8px 0;
  }
  span {
    text-align: right;
    max-width: 69%;
  }
</style>
