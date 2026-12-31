<script lang="ts" module>
  import type { TaskProgress } from '../lib/types'

  // A download goes on while the person is elsewhere, so every place sees the same one.
  const task = $state({ running: false, stopped: false, progress: null as TaskProgress | null })
</script>

<script lang="ts">
  import { api } from '../lib/api'
  import { app } from '../lib/app.svelte'
  import { bytes } from '../lib/format'
  import { text } from '../lib/text'
  import type { DatabaseSource, FilledDetails, GameDatabase } from '../lib/types'
  import AddDatabaseFile from './AddDatabaseFile.svelte'
  import Button from './Button.svelte'
  import Dialog from './Dialog.svelte'
  import DownloadDatabase from './DownloadDatabase.svelte'
  import Icon from './Icon.svelte'
  import Info from './Info.svelte'
  import Progress from './Progress.svelte'

  /** `offer` is one line on the first page of Import while no database is installed (D-42).
   *  `onlater` hides it for that import, `oninstalled` follows a download or a chosen file.
   *  Settings shows everything. */
  let {
    offer = false,
    onlater,
    oninstalled,
  }: { offer?: boolean; onlater?: () => void; oninstalled?: () => void } = $props()

  const words = text.gameDatabase
  let database = $state.raw<GameDatabase | null>(null)
  let removing = $state(false)
  let choosing = $state(false)
  /** The database the person said yes to, while it downloads and until it is added. */
  let downloading = $state.raw<DatabaseSource | null>(null)
  let installedHere = $state(false)
  let filling = $state(false)
  /** The last run of Fill in details, until it is undone. */
  let filled = $state.raw<FilledDetails | null>(null)
  let fillStatus = $state('')

  const shown = $derived(
    !offer || !database?.installed || task.running || task.stopped || installedHere,
  )

  async function load() {
    try {
      database = await api.gameDatabase()
    } catch (error) {
      // Asking for the offer can need a connection. A file can be used without one.
      database = { installed: null, offer: null }
      if (!offer) app.fail(error)
    }
  }
  $effect(() => {
    // Again when a download ends, also one that was started elsewhere.
    void task.running
    void load()
  })

  async function download() {
    installedHere = offer
    Object.assign(task, { running: true, stopped: false, progress: null })
    let stop = () => {}
    try {
      stop = await api.onTaskProgress((progress) => {
        if (progress.task === 'database') task.progress = progress
      })
      await api.downloadGameDatabase()
      oninstalled?.()
    } catch (error) {
      task.stopped = true
      app.fail(error)
    } finally {
      stop()
      task.running = false
    }
  }

  async function useFile() {
    try {
      const path = await api.pickFile(words.useFile, ['sqlite', 'gz'])
      if (!path) return
      await api.useGameDatabaseFile(path)
      installedHere = offer
      task.stopped = false
      await load()
      oninstalled?.()
    } catch (error) {
      app.fail(error)
    }
  }

  async function addFile() {
    try {
      const path = await api.pickFile(words.addFile, ['dat', 'xml', 'zip', 'ini'])
      if (path) app.databaseFile = path
    } catch (error) {
      app.fail(error)
    }
  }

  async function fill() {
    filling = true
    fillStatus = words.filling
    try {
      const run = await api.fillDetails()
      fillStatus = words.filled(run.details, run.games)
      // A run that filled nothing leaves the Undo of the one before.
      if (run.change !== null) filled = run
    } catch (error) {
      fillStatus = ''
      app.fail(error)
    } finally {
      filling = false
    }
  }

  async function unfill() {
    try {
      if (filled?.change == null) return
      await api.undoFill(filled.change)
      filled = null
      fillStatus = words.unfilled
    } catch (error) {
      filled = null
      app.fail(error)
    }
  }

  async function remove() {
    removing = false
    try {
      await api.removeGameDatabase()
      await load()
    } catch (error) {
      app.fail(error)
    }
  }
</script>

{#if database && shown && offer}
  <section class="offer" aria-label={words.title}>
    {#if database.installed}
      <p class="added"><Icon name="verified" />{text.import.databaseAdded}</p>
    {:else}
      <Icon name="stack" />
      <div class="grow">
        <b>{text.import.database}</b>
        <small>{text.import.databaseText}</small>
        {#if task.running}
          <Progress
            label={words.downloading}
            value={task.progress?.done ?? 0}
            total={task.progress?.total ?? 0}
          />
        {/if}
      </div>
      <div class="line">
        {#if task.running}
          <small role="status">
            {task.progress
              ? words.progress(task.progress.done, task.progress.total)
              : words.downloading}
          </small>
          <Button onclick={() => api.cancelTask('database').catch((error) => app.fail(error))}>
            {words.stop}
          </Button>
        {:else}
          {#if database.offer}
            <Button icon="import" onclick={download}>
              {task.stopped ? words.resume : text.import.download(database.offer.bytes)}
            </Button>
          {/if}
          <Button kind="link" onclick={useFile}>{words.useFile}</Button>
          <Button kind="link" onclick={onlater}>{words.notNow}</Button>
        {/if}
      </div>
    {/if}
  </section>
{:else if database && shown}
  <section class="part" aria-label={words.title}>
    <h3 class="kicker">{words.title}</h3>
    {#if database.installed}
      <Info
        name={words.installed}
        value={words.version(database.installed.version, database.installed.bytes)}
      />
      {#if database.offer}
        <Info
          name={words.newer}
          value={words.version(database.offer.version, database.offer.bytes)}
        />
      {/if}
    {:else}
      <p>{words.holds}</p>
      {#if database.offer}
        <Info name={words.size} value={bytes(database.offer.bytes)} />
        <Info name={words.source} value={database.offer.source} />
        <p>{words.sent}</p>
      {:else}
        <p>{words.noOffer}</p>
      {/if}
    {/if}
    {#if task.running}
      <Progress
        label={words.downloading}
        value={task.progress?.done ?? 0}
        total={task.progress?.total ?? 0}
      />
      <div class="between">
        <small role="status">
          {task.progress
            ? words.progress(task.progress.done, task.progress.total)
            : words.downloading}
        </small>
        <Button onclick={() => api.cancelTask('database').catch((error) => app.fail(error))}>
          {words.stop}
        </Button>
      </div>
    {:else}
      <div class="line buttons">
        {#if database.offer}
          <Button kind="primary" icon="import" onclick={download}>
            {task.stopped ? words.resume : words.download}
          </Button>
        {/if}
        <Button icon="folder" onclick={useFile}>{words.useFile}</Button>
        {#if database.installed}
          <Button icon="remove" onclick={() => (removing = true)}>{words.remove}</Button>
        {/if}
      </div>
    {/if}
    <p class="apart">{words.apart}</p>
    <div class="line">
      <Button icon="import" onclick={addFile}>{words.addFile}</Button>
      <Button icon="network" onclick={() => (choosing = true)}>{words.downloadsTitle}</Button>
    </div>
    <p class="apart">{words.fillText}</p>
    <div class="line">
      <Button icon="edit" disabled={filling} onclick={fill}>{words.fill}</Button>
      {#if filled}
        <Button kind="link" icon="undo" onclick={unfill}>{text.common.undo}</Button>
      {/if}
    </div>
    <p class="status" role="status">{fillStatus}</p>
  </section>
{/if}

{#if !offer && app.databaseFile}
  <AddDatabaseFile path={app.databaseFile} onclose={() => (app.databaseFile = null)} />
{:else if !offer && downloading}
  <AddDatabaseFile source={downloading} onclose={() => (downloading = null)} />
{:else if !offer && choosing}
  <DownloadDatabase
    ondownload={(source) => {
      choosing = false
      downloading = source
    }}
    onclose={() => (choosing = false)}
  />
{/if}

{#if removing}
  <Dialog title={words.removeTitle} onclose={() => (removing = false)}>
    <p>{words.removeExplain}</p>
    {#snippet actions()}
      <Button onclick={() => (removing = false)}>{text.common.cancel}</Button>
      <Button kind="primary" icon="remove" onclick={remove}>{words.remove}</Button>
    {/snippet}
  </Dialog>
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
  .buttons {
    margin-top: 12px;
  }
  .apart {
    margin-top: 16px;
    color: var(--muted);
  }
  .status {
    margin: 8px 0 0;
  }
</style>
