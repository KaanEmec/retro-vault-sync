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
  import Icon from '../../parts/Icon.svelte'
  import { find } from '../find/words'
  import About from './About.svelte'
  import Databases from './Databases.svelte'
  import OnlineSources from './OnlineSources.svelte'

  const words = text.settings
  const links = [
    ['storage', words.vault, 'drive'],
    ['databases', text.gameDatabase.titles, 'stack'],
    ['sources', find.onlineSources, 'network'],
    ['appearance', words.appearance, 'moon'],
    ['maintenance', words.maintenance, 'settings'],
  ] as const

  function jump(id: string) {
    const heading = document.getElementById(id)
    heading?.focus({ preventScroll: true })
    heading?.scrollIntoView({ block: 'start' })
  }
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
  <div class="settings">
    <div class="index">
      <h2>{words.title}</h2>
      <div class="links">
        {#each links as [id, label, icon] (id)}
          <button type="button" onclick={() => jump(id)}>
            <Icon name={icon} />{label}
          </button>
        {/each}
      </div>
    </div>
    <div class="page">
      <div class="heading">
        <div>
          <h3 id="storage" tabindex="-1">{words.vault}</h3>
          <p>{vault.name} · {vault.path}</p>
        </div>
        <Button icon="folder" onclick={() => app.go({ name: 'start' })}>{words.openOther}</Button>
      </div>
      <section class="storage">
        {#if storage}
          <Info name={words.size} value={bytes(storage.bytes)} />
          <Info name={words.free} value={bytes(storage.freeBytes)} />
          <Info name={words.lastBackup} value={latest ? dateTime(latest.madeAt) : words.noBackup} />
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
      <Databases />
      <OnlineSources />
      <section class="part">
        <h3 id="appearance" tabindex="-1">{words.appearance}</h3>
        <Select
          label={words.theme}
          value={app.theme}
          options={themes.map((value) => ({ value, label: words.themes[value] }))}
          onchoose={(theme) => app.setTheme(theme)}
        />
      </section>
      <section class="part">
        <h3 id="maintenance" tabindex="-1">{words.maintenance}</h3>
        {#if done}<Notice icon="verified" tone="good" role="status" title={done} />{/if}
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
  .settings {
    display: flex;
    min-height: 0;
    flex: 1;
  }
  .index {
    background: var(--bar);
    width: clamp(208px, 19vw, 252px);
    padding: var(--pad);
    border-right: 1px solid var(--line);
    overflow: auto;
  }
  .links {
    display: grid;
    gap: 4px;
    margin: 18px -6px 0;
  }
  .links button {
    display: flex;
    align-items: center;
    gap: 10px;
    text-align: left;
    min-height: var(--control);
    padding: 6px 9px;
  }
  .links :global(svg) {
    color: var(--accent);
  }
  .page {
    padding-inline: max(var(--panel), (100% - clamp(208px, 19vw, 252px) - 880px)/2);
  }
  .page :global(h3[tabindex]) {
    font-size: 19px;
    font-weight: 620;
    letter-spacing: -0.015em;
    margin-bottom: 10px;
    scroll-margin-top: var(--panel);
  }
  .heading h3 {
    margin-bottom: 0;
  }
  .page :global(.part) {
    padding-top: var(--panel);
    margin-top: var(--panel);
  }
  @media (max-width: 720px) {
    .settings {
      flex-direction: column;
    }
    .index {
      width: auto;
      border-right: none;
      border-bottom: 1px solid var(--line);
      max-height: 28vh;
    }
    .links {
      display: flex;
      overflow-x: auto;
      margin-top: 6px;
    }
    .links button {
      flex: none;
    }
  }
</style>
