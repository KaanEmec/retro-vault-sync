<script lang="ts">
  import { app } from '../lib/app.svelte'
  import { text } from '../lib/text'
  import type { LibrarySummary, Vault } from '../lib/types'
  import Icon from '../parts/Icon.svelte'

  let { vault, summary, showKeys }: { vault: Vault; summary: LibrarySummary; showKeys: boolean } =
    $props()
</script>

<footer>
  <span><Icon name="drive" />{text.shell.size(vault.name, summary.bytes)}</span>
  <span class="good"><Icon name="verified" />{text.shell.verified(summary.verified)}</span>
  {#if summary.problems}
    <button type="button" class="warn" onclick={() => app.go({ name: 'attention' })}>
      <Icon name="warn" />{text.common.problems(summary.problems)}
    </button>
  {/if}
  {#if showKeys}<small>{text.shell.keys}</small>{/if}
</footer>

<style>
  footer {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px 17px;
    padding: 9px var(--pad);
    background: var(--bar);
    border-top: 1px solid var(--line);
    font-size: 12px;
    color: var(--muted);
  }
  span,
  button {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }
  .good {
    color: var(--good);
  }
  .warn {
    color: var(--warn);
  }
  small {
    margin-left: auto;
  }
  @container stage (max-width: 675px) {
    small {
      display: none;
    }
  }
</style>
