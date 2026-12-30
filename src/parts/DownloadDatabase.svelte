<script lang="ts">
  import { api } from '../lib/api'
  import { app } from '../lib/app.svelte'
  import { text } from '../lib/text'
  import type { DatabaseSource } from '../lib/types'
  import Button from './Button.svelte'
  import Dialog from './Dialog.svelte'
  import Info from './Info.svelte'

  /** The databases for this vault. One that the app may download is fetched only after a yes;
   *  for one whose site refuses apps the page opens in the browser and the person chooses the
   *  file. The list with order, Update and Remove belongs to Settings later (J25.5). */
  let {
    ondownload,
    onclose,
  }: { ondownload: (source: DatabaseSource) => void; onclose: () => void } = $props()

  const words = text.gameDatabase
  let sources = $state.raw<DatabaseSource[] | null>(null)
  let asking = $state.raw<DatabaseSource | null>(null)
  let opened = $state('')
  /** Filled in as each site answers, after the list shows. */
  let changed = $state<Record<string, boolean | null>>({})

  $effect(() => {
    api.databaseSources().then(
      async (all) => {
        sources = all
        // One site at a time. Without a connection nothing is said.
        for (const { id } of all.filter((one) => one.how !== 'person')) {
          changed[id] = await api.checkDatabase(id).catch(() => null)
        }
      },
      (error) => {
        onclose()
        app.fail(error)
      },
    )
  })

  const downloads = $derived(sources?.filter((one) => one.how !== 'person') ?? [])
  const fromSite = $derived(sources?.filter((one) => one.how === 'person') ?? [])

  async function open(source: DatabaseSource) {
    try {
      await api.openDatabasePage(source.id)
      opened = source.id
    } catch (error) {
      app.fail(error)
    }
  }

  async function choose() {
    try {
      const path = await api.pickFile(words.addFile, ['dat', 'xml', 'zip', 'ini'])
      if (!path) return
      onclose()
      app.databaseFile = path
    } catch (error) {
      app.fail(error)
    }
  }
</script>

{#if asking}
  <Dialog title={words.downloadTitle(asking.name)} onclose={() => (asking = null)}>
    <p>{asking.content}.</p>
    <Info name={words.size} value={asking.size} />
    <Info name={words.licence} value={asking.licence} />
    <Info name={words.from} value={asking.site} />
    <p><small>{asking.credit}</small></p>
    <p><small>{words.onlyApp}</small></p>
    {#snippet actions()}
      <Button onclick={() => (asking = null)}>{text.common.cancel}</Button>
      <Button kind="primary" icon="import" onclick={() => asking && ondownload(asking)}>
        {words.download}
      </Button>
    {/snippet}
  </Dialog>
{:else}
  <Dialog title={words.downloadsTitle} {onclose}>
    {#if !sources}
      <p role="status">{words.loadingSources}</p>
    {:else}
      <p>{words.forVault}</p>
      <h3 class="kicker">{words.download}</h3>
      {#if !downloads.length}<p>{words.noDownloads}</p>{/if}
      <ul aria-label={words.download}>
        {#each downloads as source (source.id)}
          <li>
            <div class="grow">
              <b>{source.name}</b>
              <small>{source.content}</small>
              <small>{source.size} · {source.licence} · {source.site}</small>
              {#if changed[source.id]}<small role="status">{words.changed}</small>{/if}
            </div>
            <Button
              icon="import"
              label={words.downloadTitle(source.name)}
              onclick={() => (asking = source)}
            >
              {words.downloadMore}
            </Button>
          </li>
        {/each}
      </ul>
      {#if fromSite.length}
        <h3 class="kicker">{words.fromSite}</h3>
        <p>{words.refusesApps}</p>
        <ul aria-label={words.fromSite}>
          {#each fromSite as source (source.id)}
            <li>
              <div class="grow">
                <b>{source.name}</b>
                <small>{source.content}</small>
                <small>{source.size} · {source.licence}</small>
                {#if opened === source.id}<small role="status">{words.opened}</small>{/if}
              </div>
              <Button
                kind="link"
                icon="link"
                label={words.openPage(source.site)}
                onclick={() => open(source)}
              >
                {words.openShort}
              </Button>
            </li>
          {/each}
        </ul>
        <Button icon="folder" onclick={choose}>{words.chooseDownloaded}</Button>
      {/if}
    {/if}
    {#snippet actions()}
      <Button onclick={onclose}>{text.common.close}</Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  p {
    margin: 0 0 8px;
  }
  ul {
    display: grid;
    gap: 10px;
    margin: 0 0 12px;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .grow {
    flex: 1;
    display: grid;
    gap: 2px;
  }
  small {
    color: var(--muted);
  }
</style>
