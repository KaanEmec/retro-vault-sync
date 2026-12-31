<script lang="ts">
  import { api } from '../lib/api'
  import { app } from '../lib/app.svelte'
  import { download, downloadGameDatabase, stopDownload } from '../lib/download.svelte'
  import { text } from '../lib/text'
  import type { GameDatabase } from '../lib/types'
  import Button from './Button.svelte'
  import Icon from './Icon.svelte'
  import Progress from './Progress.svelte'

  /** One line on the first page of Import while no database is installed (D-42). `onlater`
   *  hides it for that import, `oninstalled` follows a download or a chosen file. Settings has
   *  its own part, with every database. */
  let { onlater, oninstalled }: { onlater?: () => void; oninstalled?: () => void } = $props()

  const words = text.gameDatabase
  let database = $state.raw<GameDatabase | null>(null)
  let installedHere = $state(false)

  const shown = $derived(
    !database?.installed || download.running || download.stopped || installedHere,
  )

  async function load() {
    try {
      database = await api.gameDatabase()
    } catch {
      // Asking for the offer can need a connection. A file can be used without one.
      database = { installed: null, offer: null }
    }
  }
  $effect(() => {
    // Again when a download ends, also one that was started elsewhere.
    void download.running
    void load()
  })

  async function get() {
    installedHere = true
    if (await downloadGameDatabase()) oninstalled?.()
  }

  async function useFile() {
    try {
      const path = await api.pickFile(words.useFile, ['sqlite', 'gz'])
      if (!path) return
      await api.useGameDatabaseFile(path)
      installedHere = true
      download.stopped = false
      await load()
      oninstalled?.()
    } catch (error) {
      app.fail(error)
    }
  }
</script>

{#if database && shown}
  <section class="offer" aria-label={words.title}>
    {#if database.installed}
      <p class="added"><Icon name="verified" />{text.import.databaseAdded}</p>
    {:else}
      <Icon name="stack" />
      <div class="grow">
        <b>{text.import.database}</b>
        <small>{text.import.databaseText}</small>
        {#if download.running}
          <Progress
            label={words.downloading}
            value={download.progress?.done ?? 0}
            total={download.progress?.total ?? 0}
          />
        {/if}
      </div>
      <div class="line">
        {#if download.running}
          <small role="status">
            {download.progress
              ? words.progress(download.progress.done, download.progress.total)
              : words.downloading}
          </small>
          <Button onclick={stopDownload}>{words.stop}</Button>
        {:else}
          {#if database.offer}
            <Button icon="import" onclick={get}>
              {download.stopped ? words.resume : text.import.download(database.offer.bytes)}
            </Button>
          {/if}
          <Button kind="link" onclick={useFile}>{words.useFile}</Button>
          <Button kind="link" onclick={onlater}>{words.notNow}</Button>
        {/if}
      </div>
    {/if}
  </section>
{/if}

<style>
  p {
    margin: 0 0 8px;
  }
  .offer {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px 13px;
    padding: 11px 14px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--raised);
    color: var(--muted);
  }
  .offer .grow {
    flex: 1 1 260px;
    display: grid;
    gap: 4px;
    color: var(--text);
  }
  .offer b {
    font-weight: 580;
  }
  .added {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    color: var(--good);
  }
</style>
