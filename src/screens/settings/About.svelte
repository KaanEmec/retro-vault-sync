<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import type { Credit } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Version from '../../parts/Version.svelte'

  let { onclose }: { onclose: () => void } = $props()

  const words = text.settings
  const kinds = ['app', 'data', 'library'] as const
  let credits = $state.raw<Credit[]>([])
  api.credits().then(
    (list) => (credits = list),
    (error) => app.fail(error),
  )
</script>

<Dialog title={text.common.app} {onclose}>
  <Version />
  <p>{words.licence}</p>
  {#each kinds as kind (kind)}
    {const list = $derived(credits.filter((credit) => credit.kind === kind))}
    {#if list.length}
      <h3>{words.credits[kind]}</h3>
      <ul aria-label={words.credits[kind]}>
        {#each list as credit, i (i)}
          <li>
            <b>{credit.name}</b> <small>{credit.licence}</small>
            {#if credit.url}<small class="url">{credit.url}</small>{/if}
          </li>
        {/each}
      </ul>
    {/if}
  {/each}
  <p>{words.logs}</p>
  {#snippet actions()}
    <Button icon="doc" onclick={() => api.showLogs().catch((error) => app.fail(error))}>
      {words.showLogs}
    </Button>
  {/snippet}
</Dialog>

<style>
  h3 {
    margin-top: 18px;
  }
  ul {
    list-style: none;
    margin: 6px 0 14px;
    padding: 0;
  }
  li {
    padding: 6px 0;
    border-bottom: 1px solid var(--line);
  }
  .url {
    display: block;
    user-select: text;
  }
</style>
