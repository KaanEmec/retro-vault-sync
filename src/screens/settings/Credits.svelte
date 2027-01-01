<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import type { Credit, Database } from '../../lib/types'
  import Dialog from '../../parts/Dialog.svelte'

  /** Everyone whose work is in the app, and every database in use with its version (J25.5). */
  let { onclose }: { onclose: () => void } = $props()

  const words = text.settings
  const kinds = ['app', 'data', 'library'] as const
  let credits = $state.raw<Credit[]>([])
  api.credits().then(
    (list) => (credits = list),
    (error) => app.fail(error),
  )
  let databases = $state.raw<Database[]>([])
  api.databases().then(
    (list) => (databases = list),
    (error) => app.fail(error),
  )
</script>

<Dialog title={words.creditsTitle} {onclose}>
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
  <h3>{text.gameDatabase.inUse}</h3>
  {#if databases.length}
    <ul aria-label={text.gameDatabase.inUse}>
      {#each databases as database (database.id)}
        <li>
          <b>{database.name}</b>
          <small>{database.version} · {text.gameDatabase.licenceOf(database.licence)}</small>
          <small class="url">{database.credit}</small>
        </li>
      {/each}
    </ul>
  {:else}
    <p>{text.gameDatabase.noneInUse}</p>
  {/if}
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
