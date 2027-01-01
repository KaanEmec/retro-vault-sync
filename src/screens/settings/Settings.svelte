<script lang="ts">
  import { api } from '../../lib/api'
  import { app, type Theme } from '../../lib/app.svelte'
  import { bytes, dateTime } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { Backup, VaultStorage } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Info from '../../parts/Info.svelte'
  import Notice from '../../parts/Notice.svelte'
  import Progress from '../../parts/Progress.svelte'
  import Row from '../../parts/Row.svelte'
  import Select from '../../parts/Select.svelte'
  import Backups from '../start/Backups.svelte'
  import RestoreBackup from '../start/RestoreBackup.svelte'
  import About from './About.svelte'
  import Databases from './Databases.svelte'
  import OnlineSources from './OnlineSources.svelte'

  const words = text.settings
  const themes: Theme[] = ['system', 'light', 'dark']

  // Settings is only reachable with an open vault.
  const vault = $derived(app.vault?.state === 'open' ? app.vault.vault : null)
  let storage = $state.raw<VaultStorage | null>(null)
  let dialog = $state<'restore' | 'move' | 'rebuild' | 'json' | 'about' | null>(null)
  let restoring = $state.raw<Backup | null>(null)
  /** Set while search and thumbnails are rebuilt. */
  let rebuilding = $state.raw<{ done: number; total: number } | null>(null)
  let done = $state('')

  const latest = $derived(storage?.backups.find((backup) => !backup.beforeRestore))
  const close = () => (dialog = null)

  $effect(() => {
    // The summary changes with the library and with the vault.
    void app.summary
    api.vaultStorage().then(
      (answer) => (storage = answer),
      (error) => app.fail(error),
    )
  })

  async function attempt(work: () => Promise<void>) {
    try {
      await work()
    } catch (error) {
      app.fail(error)
    }
  }

  const rebuild = () =>
    attempt(async () => {
      done = ''
      rebuilding = { done: 0, total: 0 }
      let stop = () => {}
      try {
        stop = await api.onTaskProgress((progress) => {
          if (progress.task === 'rebuild' && rebuilding) rebuilding = progress
        })
        await api.rebuildSearch()
        done = words.rebuilt
      } finally {
        stop()
        rebuilding = null
        close()
      }
    })

  const saveJson = () =>
    attempt(async () => {
      close()
      done = ''
      const path = await api.pickSaveFile(words.jsonTitle, 'retro-vault.json')
      if (!path) return
      await api.exportJson(path)
      done = words.jsonSaved
    })

  /** Closing the dialog of a running rebuild stops it. */
  function closeRebuild() {
    if (rebuilding) void attempt(() => api.cancelTask('rebuild'))
    else close()
  }
</script>

{#if vault}
  <div class="page">
    <div class="heading">
      <div>
        <h2>{words.title}</h2>
        <p>{vault.name} · {vault.path}</p>
      </div>
      <Button icon="folder" onclick={() => app.go({ name: 'start' })}>{words.openOther}</Button>
    </div>
    {#if done}<Notice icon="verified" tone="good" role="status" title={done} />{/if}
    <div class="split">
      <div>
        <section class="part">
          <h3 class="kicker">{words.vault}</h3>
          {#if storage}
            <Info name={words.size} value={bytes(storage.bytes)} />
            <Info name={words.free} value={bytes(storage.freeBytes)} />
            <Info
              name={words.lastBackup}
              value={latest ? dateTime(latest.madeAt) : words.noBackup}
            />
          {/if}
          <Notice icon="shield" title={words.backupsTitle} text={words.backupsText} />
          <Row
            icon="undo"
            title={words.restore}
            text={words.restoreText}
            disabled={!storage?.backups.length}
            onclick={() => (dialog = 'restore')}
          />
          <Row
            icon="folder"
            title={words.showFolder}
            text={words.showFolderText}
            onclick={() => attempt(() => api.showFolder(vault.path))}
          />
          <Row
            icon="drive"
            title={words.move}
            text={words.moveText}
            onclick={() => (dialog = 'move')}
          />
        </section>
        <section class="part">
          <h3 class="kicker">{words.appearance}</h3>
          <Select
            label={words.theme}
            value={app.theme}
            options={themes.map((value) => ({ value, label: words.themes[value] }))}
            onchoose={(theme) => app.setTheme(theme)}
          />
        </section>
        <section class="part">
          <h3 class="kicker">{words.maintenance}</h3>
          <Row
            icon="refresh"
            title={words.rebuild}
            text={words.rebuildText}
            onclick={() => (dialog = 'rebuild')}
          />
          <Row
            icon="doc"
            title={words.json}
            text={words.jsonText}
            onclick={() => (dialog = 'json')}
          />
          <Row
            icon="shield"
            title={words.about}
            text={words.aboutText}
            onclick={() => (dialog = 'about')}
          />
        </section>
      </div>
      <div>
        <Databases />
        <OnlineSources />
      </div>
    </div>
  </div>

  {#if restoring}
    <RestoreBackup vaultPath={vault.path} backup={restoring} onclose={() => (restoring = null)} />
  {:else if dialog === 'restore' && storage}
    <Dialog title={words.restore} onclose={close}>
      <Backups
        backups={storage.backups}
        onchoose={(backup) => {
          close()
          restoring = backup
        }}
      />
    </Dialog>
  {:else if dialog === 'move'}
    <Dialog title={words.moveTitle} onclose={close}>
      <p>{words.moveSteps(vault.path)}</p>
    </Dialog>
  {:else if dialog === 'rebuild'}
    <Dialog title={words.rebuildTitle} onclose={closeRebuild}>
      <p>{words.rebuildExplain}</p>
      {#if rebuilding}
        <Progress label={words.rebuilding} value={rebuilding.done} total={rebuilding.total} />
      {/if}
      {#snippet actions()}
        <Button onclick={closeRebuild}>{text.common.cancel}</Button>
        <Button kind="primary" icon="refresh" disabled={!!rebuilding} onclick={rebuild}>
          {words.rebuildStart}
        </Button>
      {/snippet}
    </Dialog>
  {:else if dialog === 'json'}
    <Dialog title={words.jsonTitle} onclose={close}>
      <p>{words.jsonExplain}</p>
      {#snippet actions()}
        <Button onclick={close}>{text.common.cancel}</Button>
        <Button kind="primary" icon="export" onclick={saveJson}>{words.jsonSave}</Button>
      {/snippet}
    </Dialog>
  {:else if dialog === 'about'}
    <About onclose={close} />
  {/if}
{/if}

<style>
  @media (min-width: 696px) {
    .split {
      grid-template-columns: minmax(255px, 1fr) minmax(0, 1.25fr);
    }
  }
</style>
