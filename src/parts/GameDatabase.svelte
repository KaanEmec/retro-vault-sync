<script lang="ts" module>
  import type { TaskProgress } from '../lib/types'

  // A download goes on while the person is elsewhere, so every place sees the same one.
  const task = $state({ running: false, stopped: false, progress: null as TaskProgress | null })
  const ANSWERED = 'database-offer-answered'
</script>

<script lang="ts">
  import { api } from '../lib/api'
  import { app } from '../lib/app.svelte'
  import { bytes } from '../lib/format'
  import { text } from '../lib/text'
  import type { GameDatabase } from '../lib/types'
  import Button from './Button.svelte'
  import Dialog from './Dialog.svelte'
  import Info from './Info.svelte'
  import Progress from './Progress.svelte'

  /** `first` is the one-time offer beside the first import. Settings shows everything. */
  let { first = false }: { first?: boolean } = $props()

  const words = text.gameDatabase
  let database = $state.raw<GameDatabase | null>(null)
  let removing = $state(false)
  let answered = $state(localStorage.getItem(ANSWERED) !== null)
  let installedHere = $state(false)

  const unanswered = $derived(!answered && !database?.installed)
  const shown = $derived(!first || unanswered || task.running || task.stopped || installedHere)

  async function load() {
    try {
      database = await api.gameDatabase()
    } catch (error) {
      // Asking for the offer can need a connection. A file can be used without one.
      database = { installed: null, offer: null }
      if (!first) app.fail(error)
    }
  }
  $effect(() => {
    // Again when a download ends, also one that was started elsewhere.
    void task.running
    void load()
  })

  function answer() {
    answered = true
    localStorage.setItem(ANSWERED, 'yes')
  }

  async function download() {
    installedHere = first
    answer()
    Object.assign(task, { running: true, stopped: false, progress: null })
    let stop = () => {}
    try {
      stop = await api.onTaskProgress((progress) => {
        if (progress.task === 'database') task.progress = progress
      })
      await api.downloadGameDatabase()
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
      installedHere = first
      task.stopped = false
      answer()
      await load()
    } catch (error) {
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

{#if database && shown}
  <section class={first ? 'well' : 'part'} aria-label={words.title}>
    <h3 class={first ? undefined : 'kicker'}>{words.title}</h3>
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
        {:else if first}
          <Button kind="plain" onclick={answer}>{words.notNow}</Button>
        {/if}
      </div>
    {/if}
  </section>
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
  .buttons {
    margin-top: 12px;
  }
</style>
