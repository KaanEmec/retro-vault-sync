<script lang="ts" module>
  import type { BetterDetails, FilledDetails } from '../../lib/types'

  /** What the last check found, also after the person was elsewhere. */
  export const check = $state({ at: null as Date | null, unreachable: [] as string[] })

  const nothing = () => ({
    filling: false,
    /** The last run of Fill in details, until it is undone. */
    filled: null as FilledDetails | null,
    fillStatus: '',
    /** Better details are looked for, and what the last search found. */
    comparing: false,
    better: null as BetterDetails | null,
  })
  /** Both go on and can be undone after the person was elsewhere, such as in Needs attention. */
  export const run = $state(nothing())
  /** For another vault, or an older catalog of this one. */
  export const forgetRun = () => Object.assign(run, nothing())
  /** The open vault that `run` belongs to. */
  let ranIn: object | null = null
</script>

<script lang="ts">
  import { tick } from 'svelte'
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { download, downloadGameDatabase, stopDownload } from '../../lib/download.svelte'
  import { bytes } from '../../lib/format'
  import { text } from '../../lib/text'
  import type {
    Database,
    DatabaseChange,
    DatabaseKnown,
    DatabaseSource,
    GameDatabase,
    WaitingVault,
  } from '../../lib/types'
  import AddDatabaseFile from '../../parts/AddDatabaseFile.svelte'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import DownloadDatabase from '../../parts/DownloadDatabase.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Notice from '../../parts/Notice.svelte'
  import Progress from '../../parts/Progress.svelte'
  import Stamp from '../../parts/Stamp.svelte'
  import Badge from './Badge.svelte'
  import DatabaseChanges from './DatabaseChanges.svelte'
  import Line from './Line.svelte'

  /** Settings › Game databases: every database of the vault in the order that decides, their
   *  updates only on request (D-105), and what an update would change, asked first (D-104).
   *  It stays alive while another page is shown: a download goes on, and what it says and its
   *  Undo are still here afterwards. */
  let { shown }: { shown: boolean } = $props()
  const words = text.gameDatabase
  let list = $state.raw<Database[] | null>(null)
  /** The project's database while none is in use, with its download. */
  let project = $state.raw<GameDatabase | null>(null)
  let checking = $state(false)
  let adding = $state(false)
  let removing = $state.raw<Database | null>(null)
  /** The database whose newer version is read, or that a download from `downloading` updates. */
  let replacing = $state.raw<Database | null>(null)
  let downloading = $state.raw<DatabaseSource | null>(null)
  let changes = $state.raw<DatabaseChange[]>([])
  let reviewing = $state(false)
  /** The database that just changed, for the question about its matches. */
  let changedName = $state<string | null>(null)
  let note = $state.raw<{
    title: string
    text?: string
    undo?: () => void
    /** It is about Fill in details, whose Undo it has then. */
    fills?: boolean
  } | null>(null)
  /** What each database knows that was added or updated while this screen is open. */
  let known = $state.raw<(DatabaseKnown & { id: string; name: string })[]>([])
  /** Read aloud after a move. */
  let said = $state('')
  /** The database whose version, licence and actions are open. */
  let expanded = $state<string | null>(null)
  $effect.pre(() => {
    void app.vault
    if (ranIn === app.opened) return
    ranIn = app.opened
    forgetRun()
  })

  /** The vaults that wait for their copies of the databases that earlier versions kept. */
  let waiting = $state.raw<WaitingVault[]>([])

  /** Check now couldn't reach its site. */
  const away = (database: Database) => check.unreachable.includes(database.id)
  const asked = $derived((list ?? []).filter((one) => one.kind !== 'file'))
  /** No site could be reached. */
  const offline = $derived(asked.length > 0 && asked.every(away))
  const newer = $derived((list ?? []).filter((one) => one.newer && !away(one)))
  const readAgain = $derived((list ?? []).filter((one) => one.readAgain))
  /** Nothing is asked before this page was opened once. */
  let opened = $state(false)
  $effect(() => {
    if (shown) opened = true
  })

  async function attempt(work: () => Promise<void>) {
    try {
      await work()
    } catch (error) {
      app.fail(error)
    }
  }

  async function load() {
    const [all, open, wait] = await Promise.all([
      api.databases(),
      api.databaseChanges(),
      api.databasesWaiting(),
    ])
    list = all
    changes = open
    waiting = wait
    // The size of the offer comes from the project's release page, so it is asked for once, and
    // only where it is shown.
    if (!all.length && !project?.offer) {
      project = await api.gameDatabase().catch(() => ({ installed: null, offer: null }))
    }
  }
  $effect(() => {
    // Again when a download ends, also one that was started elsewhere, and when the vault
    // changes.
    void download.running
    void app.summary
    if (opened) void attempt(load)
  })

  const checkNow = () =>
    attempt(async () => {
      checking = true
      try {
        const found = await api.checkDatabases()
        list = found
        check.unreachable = found.filter((one) => one.unreachable).map((one) => one.id)
      } finally {
        check.at = new Date()
        checking = false
      }
    })

  /** Such as for a vault that was deleted: the files go once every other vault has its copy. */
  const stopWaiting = (vault: WaitingVault) =>
    attempt(async () => {
      await api.stopWaitingFor(vault.id)
      waiting = await api.databasesWaiting()
    })

  async function move(database: Database, by: -1 | 1) {
    if (!list) return
    const from = list.indexOf(database)
    const to = from + by
    if (to < 0 || to >= list.length) return
    const order = [...list]
    order.splice(from, 1)
    order.splice(to, 0, database)
    await attempt(async () => {
      await api.setDatabaseOrder(order.map((one) => one.id))
      list = order
      said = words.moved(database.name, to + 1, order.length)
      // The button moved with its row: it keeps the focus for the next press.
      await tick()
      const button = document.getElementById(`move-${by}-${database.id}`)
      button?.focus()
    })
  }

  /** After a database was added or updated: what it knows, and the games it would match
   *  differently, or a note. */
  async function done(id: string, name: string, updated: boolean) {
    await load()
    const knows = { id, name, ...(await api.databaseKnown(id)) }
    known = [...known.filter((one) => one.id !== id), knows]
    if (changes.length) {
      changedName = name
      // On another page the question waits in its notice.
      reviewing = shown
    } else {
      note = { title: updated ? words.updated(name) : words.added(name), text: words.noChange }
    }
  }

  async function update(database: Database) {
    note = null
    if (database.kind === 'project') {
      if (await downloadGameDatabase()) {
        await attempt(() => done(database.id, database.name, true))
      }
    } else if (database.source) {
      const sources = await api.databaseSources().catch(() => [])
      replacing = database
      downloading = sources.find((one) => one.id === database.source) ?? null
    }
  }

  const chooseNewer = (database: Database) =>
    attempt(async () => {
      const path = await api.pickFile(words.addFile, ['dat', 'xml', 'zip', 'ini'])
      if (!path) return
      replacing = database
      app.databaseFile = path
    })

  const useFile = () =>
    attempt(async () => {
      const path = await api.pickFile(words.useFile, ['sqlite', 'gz'])
      if (!path) return
      await api.useGameDatabaseFile(path)
      download.stopped = false
      await done('project', words.projectRow, false)
    })

  const remove = (database: Database) =>
    attempt(async () => {
      removing = null
      await api.removeDatabase(database.id)
      known = known.filter((one) => one.id !== database.id)
      note = { title: words.removed(database.name), text: words.removedText }
      await load()
    })

  const answer = (change: number[], keep: number[]) =>
    attempt(async () => {
      reviewing = false
      if (keep.length) await api.answerQuestions(keep, 'reject')
      await api.answerQuestions(change, 'accept')
      note = { title: words.changed(change.length), text: words.changedText, undo }
      await load()
    })

  const keepAll = () =>
    attempt(async () => {
      reviewing = false
      await api.answerQuestions(
        changes.map((one) => one.questionId),
        'reject',
      )
      note = { title: words.kept, text: words.keptText }
      await load()
    })

  const undo = () =>
    attempt(async () => {
      note = null
      await api.undoAnswers()
      note = { title: words.undone }
      await load()
    })

  /** Fills the empty details right after a database was added, with its Undo in the same place. */
  async function fillNow() {
    note = null
    await fill()
    if (!run.fillStatus) return
    note = {
      title: run.fillStatus,
      fills: true,
      undo: run.filled
        ? async () => {
            await unfill()
            note = run.fillStatus ? { title: run.fillStatus, fills: true } : null
          }
        : undefined,
    }
  }

  async function fill() {
    run.filling = true
    if (note?.fills) note = null
    run.fillStatus = words.filling
    try {
      const filled = await api.fillDetails()
      run.fillStatus = words.filled(filled.details, filled.games, filled.titles)
      // A run that filled nothing leaves the Undo of the one before.
      if (filled.change !== null) run.filled = filled
      // Their counts of empty details are out of date.
      known = []
    } catch (error) {
      run.fillStatus = ''
      app.fail(error)
    } finally {
      run.filling = false
    }
  }

  async function findBetter() {
    run.comparing = true
    run.better = null
    await attempt(async () => {
      run.better = await api.findBetterDetails()
    })
    run.comparing = false
  }

  async function unfill() {
    try {
      if (run.filled?.change == null) return
      await api.undoFill(run.filled.change)
      run.filled = null
      run.fillStatus = words.unfilled
    } catch (error) {
      run.filled = null
      app.fail(error)
    }
  }

  function from(database: Database) {
    if (database.kind === 'project') return words.fromProject
    if (database.kind === 'download') return words.fromSource(database.name)
    return words.fromFile
  }
</script>

{#if shown}
  <div class="heading">
    <h3 tabindex="-1">{words.titles}</h3>
    <Button kind="primary" icon="plus" disabled={download.running} onclick={() => (adding = true)}>
      {words.addDatabase}
    </Button>
  </div>
  <div role="region" aria-label={words.titles}>
    {#if note}
      <Notice icon="verified" tone="good" role="status" title={note.title} text={note.text}>
        {#snippet action()}
          {#if note?.undo}<Button kind="link" icon="undo" onclick={note.undo}>
              {text.common.undo}
            </Button>{/if}
        {/snippet}
      </Notice>
    {/if}
    {#each known as one (one.id)}
      <Notice
        icon="check"
        role="status"
        title={words.knows(one.name, one.games)}
        text={words.knowsText(one.games - one.byName, one.byName, one.details, one.unfilled)}
      >
        {#snippet action()}
          {#if one.details}
            <Button icon="edit" disabled={run.filling} onclick={fillNow}>{words.fillNow}</Button>
          {/if}
        {/snippet}
      </Notice>
    {/each}
    {#if list && !list.length}
      <div class="frame">
        <h4>{words.none}</h4>
        <p>{words.noneText}</p>
        {#if download.running}
          <Progress
            label={words.downloading}
            value={download.progress?.done ?? 0}
            total={download.progress?.total ?? 0}
          />
          <div class="between">
            <small role="status">
              {download.progress
                ? words.progress(download.progress.done, download.progress.total)
                : words.downloading}
            </small>
            <Button onclick={stopDownload}>{words.stop}</Button>
          </div>
        {:else}
          <p class="muted">
            {project?.offer
              ? words.offer(project.offer.source)
              : project
                ? words.noOffer
                : words.looking}
          </p>
          <div class="between">
            <Button icon="folder" onclick={useFile}>{words.useFile}</Button>
            {#if project?.offer}
              <Button
                kind="primary"
                icon="import"
                onclick={async () => {
                  if (await downloadGameDatabase()) {
                    await attempt(() => done('project', words.projectRow, false))
                  }
                }}
              >
                {download.stopped ? words.resume : words.downloadSize(bytes(project.offer.bytes))}
              </Button>
            {/if}
          </div>
        {/if}
      </div>
    {:else if list}
      {#if waiting.length}
        <Notice
          icon="unknown"
          title={words.waiting(...waiting.map((vault) => vault.name))}
          text={words.waitingText}
        >
          {#snippet action()}
            {#each waiting as vault (vault.id)}
              <Button kind="link" onclick={() => stopWaiting(vault)}>
                {words.stopWaiting(vault.name)}
              </Button>
            {/each}
          {/snippet}
        </Notice>
      {/if}
      {#if check.unreachable.length}
        {const names = $derived(asked.filter(away).map((one) => one.name))}
        <Notice
          icon="network"
          tone="warn"
          role="status"
          title={offline ? words.offline : words.someOffline(...names)}
          text={offline ? words.offlineText : words.someOfflineText}
        />
      {/if}
      {#if newer.length}
        <Notice
          icon="import"
          role="status"
          title={words.updates(newer.length)}
          text={words.updatesText}
        />
      {/if}
      {#if readAgain.length}
        <Notice
          icon="import"
          title={words.readAgainTitle(...readAgain.map((one) => one.name))}
          text={words.readAgainText}
        />
      {/if}
      {#if changes.length && !reviewing}
        <Notice icon="unknown" title={words.pending(changes.length)}>
          {#snippet action()}
            <Button onclick={() => ((changedName = null), (reviewing = true))}>
              {words.review}
            </Button>
          {/snippet}
        </Notice>
      {/if}
      {#if download.running}
        <div class="between">
          <Progress
            label={words.downloading}
            value={download.progress?.done ?? 0}
            total={download.progress?.total ?? 0}
          />
          <Button onclick={stopDownload}>{words.stop}</Button>
        </div>
      {/if}
      <div class="between">
        <h4>{words.priority}</h4>
        <Button kind="link" icon="refresh" disabled={checking} onclick={checkNow}>
          {checking ? words.checking : check.at ? words.checkAgain : words.checkNow}
        </Button>
      </div>
      <p class="muted">
        {words.priorityText}
        {#if check.at && !offline && !checking}
          {words.checkedAt(check.at.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }))}
        {/if}
      </p>
      <ol aria-label={words.listLabel}>
        {#each list as database, k (database.id)}
          {const open = $derived(expanded === database.id)}
          <li>
            <div class="row">
              <span class="rank" aria-hidden="true">{k + 1}</span>
              <Stamp
                icon={database.kind === 'file' ? 'doc' : 'stack'}
                tone={database.kind === 'file' ? 'blue' : 'mint'}
              />
              <div class="name">
                <button
                  type="button"
                  aria-expanded={open}
                  onclick={() => (expanded = open ? null : database.id)}
                >
                  <b>{database.name}</b><Icon name={open ? 'up' : 'down'} />
                </button>
                <small>{words.kinds[database.kind]} · {bytes(database.bytes)}</small>
              </div>
              {#if database.newer && !away(database) && database.kind !== 'file'}
                <Button
                  icon="import"
                  label={words.updateLabel(database.name, database.size)}
                  disabled={download.running}
                  onclick={() => update(database)}
                >
                  {words.update(database.size)}
                </Button>
              {:else if database.readAgain && database.kind === 'download'}
                <Button
                  icon="refresh"
                  label={words.readAgainLabel(database.name, database.size)}
                  disabled={download.running}
                  onclick={() => update(database)}
                >
                  {words.readAgain(database.size)}
                </Button>
              {:else if database.kind !== 'file'}
                {#if away(database) || database.newer === null}
                  <Badge plain>{words.unchecked}</Badge>
                {:else}
                  <Badge icon="check">{words.upToDate}</Badge>
                {/if}
              {/if}
              <span class="moves">
                <Button
                  kind="icon"
                  icon="up"
                  id={`move--1-${database.id}`}
                  label={words.moveUp(database.name)}
                  aria-disabled={k === 0}
                  onclick={() => move(database, -1)}
                />
                <Button
                  kind="icon"
                  icon="down"
                  id={`move-1-${database.id}`}
                  label={words.moveDown(database.name)}
                  aria-disabled={k === list.length - 1}
                  onclick={() => move(database, 1)}
                />
              </span>
            </div>
            {#if open}
              <div class="reveal">
                <div>
                  <b>{words.content(database.consoles, database.games)}</b>
                  {#if database.games || database.fields.length}
                    <small>{words.gives(database.games > 0, ...database.fields)}</small>
                  {/if}
                  <small>
                    {words.versionOf(database.version)} · {from(database)} · {words.licenceOf(
                      database.licence,
                    )}
                  </small>
                </div>
                <div class="between">
                  {#if database.kind === 'file'}
                    <Button
                      icon="folder"
                      label={words.chooseNewerLabel(database.name)}
                      onclick={() => chooseNewer(database)}
                    >
                      {words.chooseNewer}
                    </Button>
                  {/if}
                  <span class="remove">
                    <Button
                      kind="plain"
                      icon="remove"
                      label={words.removeLabel(database.name)}
                      onclick={() => (removing = database)}
                    >
                      {words.remove}
                    </Button>
                  </span>
                </div>
              </div>
            {/if}
          </li>
        {/each}
      </ol>
    {/if}
    <p class="sr-only" role="status">{said}</p>

    <section>
      <h4>{words.details}</h4>
      <Line
        icon="edit"
        tone="mint"
        title={words.fill}
        text={(!note?.fills && run.fillStatus) || words.fillShort}
        live
      >
        {#snippet action()}
          {#if run.filled && !note?.fills}
            <Button kind="plain" icon="undo" onclick={unfill}>{text.common.undo}</Button>
          {/if}
          <Button icon="edit" disabled={run.filling || !list?.length} onclick={fill}>
            {words.fillGaps}
          </Button>
        {/snippet}
      </Line>
      <Line
        icon="search"
        tone="violet"
        title={words.better}
        text={run.comparing
          ? words.finding
          : run.better
            ? words.found(run.better.details, run.better.games)
            : words.betterShort}
        live
      >
        {#snippet action()}
          {#if run.better?.details}
            <Button
              icon="next"
              onclick={() => app.go({ name: 'attention', type: 'better-detail' })}
            >
              {words.review}
            </Button>
          {/if}
          <Button
            icon="search"
            disabled={run.comparing || run.filling || !list?.length}
            onclick={findBetter}
          >
            {words.compare}
          </Button>
        {/snippet}
      </Line>
    </section>
    <details>
      <summary>{words.whichFields}</summary>
      <p>{words.fillText}</p>
      <p>{words.betterText}</p>
      <p>{words.order}</p>
    </details>
    <details>
      <summary>{words.whatFor}</summary>
      <p>{words.listText}</p>
      <p>{words.checkText}</p>
    </details>
  </div>

  {#if app.databaseFile}
    <AddDatabaseFile
      path={app.databaseFile}
      replaces={replacing}
      onadded={(id) => {
        const name = replacing?.name ?? app.databaseFile?.split(/[\\/]/).pop() ?? ''
        const updated = !!replacing
        void attempt(() => done(id, name, updated))
      }}
      onclose={() => {
        app.databaseFile = null
        replacing = null
      }}
    />
  {:else if downloading}
    <AddDatabaseFile
      source={downloading}
      replaces={replacing}
      onadded={(id) => {
        const name = downloading?.name ?? ''
        const updated = !!replacing
        void attempt(() => done(id, name, updated))
      }}
      onclose={() => {
        downloading = null
        replacing = null
      }}
    />
  {:else if adding}
    <DownloadDatabase
      inUse={(list ?? []).flatMap((one) => (one.source ? [one.source] : []))}
      ondownload={(source) => {
        adding = false
        downloading = source
      }}
      onclose={() => (adding = false)}
    />
  {:else if reviewing && changes.length}
    <DatabaseChanges
      {changes}
      database={changedName}
      onchange={answer}
      onkeep={keepAll}
      onclose={() => (reviewing = false)}
    />
  {/if}

  {#if removing}
    {const database = $derived(removing)}
    <Dialog title={words.removeOne(database.name)} onclose={() => (removing = null)}>
      <p>{words.removeOneText}</p>
      {#snippet actions()}
        <Button onclick={() => (removing = null)}>{text.common.cancel}</Button>
        <Button kind="primary" icon="remove" onclick={() => remove(database)}>
          {words.remove}
        </Button>
      {/snippet}
    </Dialog>
  {/if}
{/if}

<style>
  p {
    margin: 4px 0 10px;
  }
  .frame {
    padding: 16px 18px;
    border: 1px solid var(--line);
    border-radius: 9px;
    background: var(--bar);
  }
  .between {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px;
  }
  .between > :global([role='progressbar']) {
    flex: 1;
  }
  ol {
    margin: 0;
    padding: 0;
    list-style: none;
    border-top: 1px solid var(--line);
  }
  li {
    border-bottom: 1px solid var(--line);
  }
  .row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
    min-height: 66px;
    padding: 11px 2px;
  }
  .rank {
    min-width: 19px;
    text-align: center;
    font-weight: 650;
    color: var(--muted);
  }
  .name {
    flex: 1 1 130px;
  }
  .name button {
    display: inline-flex;
    align-items: center;
    gap: 9px;
    min-height: 26px;
    font-size: 14px;
    text-align: left;
  }
  .name button:hover {
    background: none;
    color: var(--accent);
  }
  small {
    display: block;
    margin-top: 2px;
    font-size: 12.5px;
  }
  .moves {
    display: inline-flex;
  }
  .reveal {
    display: grid;
    gap: 12px;
    padding: 14px 18px;
    border-top: 1px solid var(--line);
    background: var(--bar);
  }
  .remove {
    margin-left: auto;
    color: var(--warn);
  }
  details {
    margin-top: 9px;
  }
  summary {
    width: fit-content;
    padding: 6px 0;
    border-radius: var(--radius);
    font-weight: 570;
    color: var(--accent);
  }
  details p {
    color: var(--muted);
    line-height: 1.5;
  }
  @media (max-width: 640px) {
    .row {
      gap: 8px;
      min-height: 58px;
      padding-block: 9px;
    }
  }
</style>
