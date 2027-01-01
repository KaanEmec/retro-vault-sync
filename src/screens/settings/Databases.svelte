<script lang="ts" module>
  /** What the last Check now found, also after the person was elsewhere. */
  export const check = $state({ at: null as Date | null, unreachable: [] as string[] })
</script>

<script lang="ts">
  import { tick } from 'svelte'
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { download, downloadGameDatabase, stopDownload } from '../../lib/download.svelte'
  import { bytes } from '../../lib/format'
  import { text } from '../../lib/text'
  import type {
    BetterDetails,
    Database,
    DatabaseChange,
    DatabaseKnown,
    DatabaseSource,
    FilledDetails,
    GameDatabase,
    WaitingVault,
  } from '../../lib/types'
  import AddDatabaseFile from '../../parts/AddDatabaseFile.svelte'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import DownloadDatabase from '../../parts/DownloadDatabase.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Info from '../../parts/Info.svelte'
  import Notice from '../../parts/Notice.svelte'
  import Progress from '../../parts/Progress.svelte'
  import DatabaseChanges from './DatabaseChanges.svelte'

  /** Settings › Game databases: every database of the vault in the order that decides, their
   *  updates only on request (D-105), and what an update would change, asked first (D-104). */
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
  let filling = $state(false)
  /** The last run of Fill in details, until it is undone. */
  let filled = $state.raw<FilledDetails | null>(null)
  let fillStatus = $state('')
  /** Better details are looked for, and what the last search found. */
  let comparing = $state(false)
  let better = $state.raw<BetterDetails | null>(null)

  /** The vaults that wait for their copies of the databases that earlier versions kept. */
  let waiting = $state.raw<WaitingVault[]>([])

  /** Check now couldn't reach its site. */
  const away = (database: Database) => check.unreachable.includes(database.id)
  const asked = $derived((list ?? []).filter((one) => one.kind !== 'file'))
  /** No site could be reached. */
  const offline = $derived(asked.length > 0 && asked.every(away))
  const newer = $derived((list ?? []).filter((one) => one.newer && !away(one)))
  const readAgain = $derived((list ?? []).filter((one) => one.readAgain))

  async function attempt(work: () => Promise<void>) {
    try {
      await work()
    } catch (error) {
      app.fail(error)
    }
  }

  async function load() {
    const [all, offer, open, wait] = await Promise.all([
      api.databases(),
      api.gameDatabase().catch(() => ({ installed: null, offer: null })),
      api.databaseChanges(),
      api.databasesWaiting(),
    ])
    list = all
    project = offer
    changes = open
    waiting = wait
  }
  $effect(() => {
    // Again when a download ends, also one that was started elsewhere, and when the vault
    // changes.
    void download.running
    void app.summary
    void attempt(load)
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
      reviewing = true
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
    if (!fillStatus) return
    note = {
      title: fillStatus,
      fills: true,
      undo: filled
        ? async () => {
            await unfill()
            note = fillStatus ? { title: fillStatus, fills: true } : null
          }
        : undefined,
    }
  }

  async function fill() {
    filling = true
    if (note?.fills) note = null
    fillStatus = words.filling
    try {
      const run = await api.fillDetails()
      fillStatus = words.filled(run.details, run.games, run.titles)
      // A run that filled nothing leaves the Undo of the one before.
      if (run.change !== null) filled = run
      // Their counts of empty details are out of date.
      known = []
    } catch (error) {
      fillStatus = ''
      app.fail(error)
    } finally {
      filling = false
    }
  }

  async function findBetter() {
    comparing = true
    better = null
    await attempt(async () => {
      better = await api.findBetterDetails()
    })
    comparing = false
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

  function status(database: Database): {
    icon: 'file' | 'dash' | 'import' | 'verified'
    words: string
  } {
    if (database.kind === 'file') return { icon: 'file', words: words.addedByYou }
    if (away(database) || database.newer === null) return { icon: 'dash', words: words.unchecked }
    if (database.newer) return { icon: 'import', words: words.newerFlag }
    return { icon: 'verified', words: words.upToDate }
  }

  function from(database: Database) {
    if (database.kind === 'project') return words.fromProject
    if (database.kind === 'download') return words.fromSource(database.name)
    return words.fromFile
  }
</script>

<section class="part" aria-label={words.titles}>
  <h3 id="databases" tabindex="-1">{words.titles}</h3>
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
          <Button icon="edit" disabled={filling} onclick={fillNow}>{words.fillNow}</Button>
        {/if}
      {/snippet}
    </Notice>
  {/each}
  {#if list && !list.length}
    <p>{words.noneText}</p>
    <Info name={words.status} value={words.none} />
    {#if project?.offer}
      <Info name={words.size} value={bytes(project.offer.bytes)} />
      <Info name={words.source} value={project.offer.source} />
      <p><small>{words.sent}</small></p>
    {:else}
      <p>{words.noOffer}</p>
    {/if}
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
      <div class="line">
        <Button kind="link" onclick={useFile}>{words.useFile}</Button>
        <Button icon="plus" onclick={() => (adding = true)}>{words.others}</Button>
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
            {download.stopped ? words.resume : words.download}
          </Button>
        {/if}
      </div>
    {/if}
  {:else if list}
    <p>{words.listText}</p>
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
      >
        {#snippet action()}
          <Button kind="link" icon="refresh" disabled={checking} onclick={checkNow}>
            {words.checkAgain}
          </Button>
        {/snippet}
      </Notice>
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
          <Button onclick={() => ((changedName = null), (reviewing = true))}>{words.review}</Button>
        {/snippet}
      </Notice>
    {/if}
    <div class="between">
      <small>
        {checking
          ? words.checking
          : check.at && !offline
            ? words.checkedAt(
                check.at.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }),
              )
            : words.notChecked}
      </small>
      {#if !check.unreachable.length}
        <Button kind="link" icon="refresh" disabled={checking} onclick={checkNow}>
          {words.checkNow}
        </Button>
      {/if}
    </div>
    <ol aria-label={words.listLabel}>
      {#each list as database, k (database.id)}
        {const flag = $derived(status(database))}
        <li>
          <div class="head">
            <span class="rank" aria-hidden="true">{k + 1}</span>
            <b>{database.name}</b>
            <span class="flag"><Icon name={flag.icon} />{flag.words}</span>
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
          <small>
            {words.content(database.consoles, database.games)} · {bytes(database.bytes)} · {database.version}
          </small>
          {#if database.games || database.fields.length}
            <small>{words.gives(database.games > 0, ...database.fields)}</small>
          {/if}
          <small>{words.licenceOf(database.licence)}</small>
          <small>{from(database)}</small>
          <div class="line">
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
            {/if}
            {#if database.kind === 'file'}
              <Button
                kind="link"
                icon="folder"
                label={words.chooseNewerLabel(database.name)}
                onclick={() => chooseNewer(database)}
              >
                {words.chooseNewer}
              </Button>
            {/if}
            <Button
              kind="link"
              icon="remove"
              label={words.removeLabel(database.name)}
              onclick={() => (removing = database)}
            >
              {words.remove}
            </Button>
          </div>
        </li>
      {/each}
    </ol>
    <p><small>{words.order}</small></p>
    <p><small>{words.checkText}</small></p>
    <Button icon="plus" onclick={() => (adding = true)}>{words.addDatabase}</Button>
  {/if}
  <p class="sr-only" role="status">{said}</p>
  <p class="apart">{words.fillText}</p>
  <div class="line">
    <Button icon="edit" disabled={filling} onclick={fill}>{words.fill}</Button>
    {#if filled && !note?.fills}
      <Button kind="link" icon="undo" onclick={unfill}>{text.common.undo}</Button>
    {/if}
  </div>
  <p class="fill" role="status">{note?.fills ? '' : fillStatus}</p>
  <p class="apart">{words.betterText}</p>
  <div class="line">
    <Button icon="search" disabled={comparing || filling} onclick={findBetter}>
      {words.better}
    </Button>
    {#if better?.details}
      <Button kind="link" onclick={() => app.go({ name: 'attention', type: 'better-detail' })}>
        {words.reviewBetter}
      </Button>
    {/if}
  </div>
  <p class="fill" role="status">
    {comparing ? words.finding : better ? words.found(better.details, better.games) : ''}
  </p>
</section>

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
      <Button kind="primary" icon="remove" onclick={() => remove(database)}>{words.remove}</Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  p {
    margin: 0 0 8px;
  }
  ol {
    margin: 10px 0;
    padding: 0;
    list-style: none;
    border-block: 1px solid var(--line);
  }
  li {
    display: grid;
    gap: 2px;
    padding: 10px 0;
  }
  li + li {
    border-top: 1px solid var(--line);
  }
  .head {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }
  .rank {
    min-width: 20px;
    padding: 2px;
    background: var(--soft);
    border-radius: 4px;
    text-align: center;
    color: var(--text);
    font-variant-numeric: tabular-nums;
  }
  .flag {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--muted);
    font-size: 0.9em;
  }
  .moves {
    display: inline-flex;
    gap: 2px;
    margin-left: auto;
  }
  small {
    color: var(--muted);
  }
  .apart {
    margin-top: 16px;
    color: var(--muted);
  }
  .fill {
    margin: 8px 0 0;
  }
</style>
