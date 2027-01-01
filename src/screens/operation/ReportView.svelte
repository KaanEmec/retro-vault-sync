<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { dateTime, number } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { LibraryPart, Report, ReportItem, UndoImportPreview } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Info from '../../parts/Info.svelte'
  import Losses from '../../parts/Losses.svelte'
  import Notice from '../../parts/Notice.svelte'
  import { task } from '../export/task.svelte'
  import RememberReport from './RememberReport.svelte'
  import SaveReport from './SaveReport.svelte'
  import { headline, isPartial } from './headline'

  /** `onchanged` loads the report again, for example after Undo. */
  let { report, onchanged }: { report: Report; onchanged?: () => void } = $props()

  /** A long list is cut here. The saved report has all of it. */
  const MOST = 100
  const operation = $derived(report.operation)
  const isImport = $derived(operation.kind === 'import')
  const complete = $derived(operation.state === 'done' && !isPartial(report))
  /** Whether the vault has every saved game that the person wanted. */
  const hasSaves = $derived(
    !!report.saves?.inVault &&
      report.saves.inVault === report.saves.files - report.saves.statesLeft &&
      !report.saves.leftOut.length,
  )

  let saving = $state(false)
  let savedAs = $state<string | null>(null)
  let undoing = $state.raw<UndoImportPreview | null>(null)

  async function askUndo() {
    try {
      undoing = await api.undoImportPreview(operation.id)
    } catch (error) {
      app.fail(error)
    }
  }
  async function undo() {
    const seen = undoing!
    undoing = null
    try {
      await api.undoImport(seen)
      onchanged?.()
    } catch (error) {
      app.fail(error)
    }
  }
</script>

{#snippet items(list: ReportItem[])}
  {#each list.slice(0, MOST) as { name, detail }, i (i)}
    <li><b>{name}</b> <small>{detail}</small></li>
  {/each}
  {#if list.length > MOST}<li>{text.operation.more(list.length - MOST)}</li>{/if}
{/snippet}
{#snippet group(title: string, list: ReportItem[])}
  {#if list.length}
    <details>
      <summary>{title}</summary>
      <ul>{@render items(list)}</ul>
    </details>
  {/if}
{/snippet}

<div class="stage report">
  <div class="kicker">{text.operation.from(operation.place, operation.productName)}</div>
  <div class="line">
    <span class={['symbol', { complete }]}>
      <Icon name={complete ? 'verified' : 'warn'} size={22} />
    </span>
    <h2>{report.undo === 'undone' ? text.operation.undone : headline(report)}</h2>
  </div>
  {#if report.undo === 'undone'}
    <p>{report.saves?.inVault ? text.operation.undoneSavesStay : text.operation.undoneText}</p>
  {/if}
  <p>
    {#if isImport && !complete}
      {text.operation.partialText(report.gamesAdded, operation.games)}<br />
    {/if}
    {report.root}
    {#each Object.entries(report.folders) as [part, path] (part)}
      <br />{text.export.parts[part as LibraryPart]} → {path}
    {/each}
  </p>

  {#if report.firstLine}<Notice icon="shield" title={report.firstLine} />{/if}
  {#if report.failed.length}
    <Notice icon="missing" tone="bad" title={text.operation.failed(report.failed.length)}>
      <ul>{@render items(report.failed)}</ul>
    </Notice>
  {/if}
  <section class="part">
    <div class="kicker">{text.operation.result}</div>
    {#if isImport}
      <Info name={text.operation.added} value={number(report.gamesAdded)} />
    {/if}
    <Info name={text.operation.written} value={number(report.filesWritten)} />
    {#if report.filesUpdated}
      <Info name={text.operation.updated} value={number(report.filesUpdated)} />
    {/if}
    <Info name={text.operation.identical} value={number(report.filesIdentical)} />
    {#if isImport}
      {#each [[report.gamesUpdated, text.operation.gamesUpdated], [report.filledDetails, text.operation.filledIn], [report.replaced, text.operation.replacedKept], [report.later, text.operation.later], [report.artworkLinked, text.operation.artworkLinked], [report.artworkLeftOut, text.operation.artworkLeftOut]] as const as [amount, words], i (i)}
        {#if amount}<p>{words(amount)}</p>{/if}
      {/each}
    {/if}
    {#if operation.endedAt}
      <Info name={text.operation.endedAt} value={dateTime(operation.endedAt)} />
    {/if}
  </section>
  {#if report.saves}
    <Notice
      icon="shield"
      tone={hasSaves ? 'good' : 'warn'}
      title={hasSaves ? text.operation.keepCard : text.operation.keepCardToo}
      text={text.operation.saves(report.saves)}
    />
  {/if}
  {#if isImport}
    <Notice
      icon="shield"
      tone="good"
      title={text.operation.safeSource}
      text={text.operation.safeSourceText}
    />
  {:else}
    <Notice
      icon="shield"
      tone="good"
      title={text.operation.afterExport}
      text={text.operation.untouched}
    >
      <ol>
        {#each report.steps.slice(0, 3) as step (step)}<li>{step}</li>{/each}
      </ol>
    </Notice>
  {/if}

  {#if report.skipped.length || report.renamed.length || report.losses.length || (!isImport && report.help.length)}
    <section class="part">
      {@render group(text.operation.skipped(report.skipped.length), report.skipped)}
      {@render group(text.operation.renamed(report.renamed.length), report.renamed)}
      {#if report.losses.length}
        <details>
          <summary>{text.operation.losses(report.losses.length)}</summary>
          <Losses losses={report.losses} />
        </details>
      {/if}
      {#if !isImport && report.help.length}
        <details>
          <summary>{text.operation.help}</summary>
          <ul>
            {#each report.help as line (line)}<li>{line}</li>{/each}
          </ul>
        </details>
      {/if}
    </section>
  {/if}

  {#if !isImport && report.request && ['done', 'partial'].includes(operation.state)}
    <RememberReport {report} />
  {/if}
  {#if report.undo === 'possible'}
    <Notice icon="undo" title={text.operation.undoLine} text={text.operation.undoLineText}>
      {#snippet action()}
        <Button icon="undo" onclick={askUndo}>{text.operation.undo}</Button>
      {/snippet}
    </Notice>
  {/if}
  {#if savedAs}
    <Notice icon="verified" role="status" title={text.operation.saved} text={savedAs} />
  {/if}
  <div class="actions">
    <Button kind="link" onclick={() => app.go({ name: 'activity' })}>{text.operation.all}</Button>
    <Button icon="doc" onclick={() => (saving = true)}>{text.operation.save}</Button>
    {#if !isImport}
      <Button icon="export" onclick={() => task.again(report)}>{text.export.again}</Button>
    {/if}
    {#if isImport && report.gamesAdded && report.undo !== 'undone'}
      <Button
        kind="primary"
        icon="arrow"
        onclick={() =>
          app.go({ name: 'vault', games: { kind: 'import', operation: operation.id } })}
      >
        {text.operation.view}
      </Button>
    {:else}
      <Button kind="primary" icon="arrow" onclick={() => app.backToVault()}>
        {text.operation.finish}
      </Button>
    {/if}
  </div>
</div>

{#if undoing}
  <Dialog title={text.operation.undoTitle} onclose={() => (undoing = null)}>
    {#if undoing.gamesAdded || undoing.gamesChanged}
      <p>{text.operation.undoText(undoing.gamesAdded, undoing.gamesChanged)}</p>
    {/if}
    {#if undoing.systemFilesStay}
      <p>{text.operation.systemFilesStay(undoing.systemFilesStay)}</p>
    {/if}
    {#if report.saves?.inVault}<p>{text.operation.savesStay}</p>{/if}
    {#if undoing.editedSince.length}
      <p>{text.operation.editedSince}</p>
      <ul>
        {#each undoing.editedSince as title, i (i)}<li>{title}</li>{/each}
      </ul>
    {/if}
    {#if undoing.leftWithout.length}
      <p>{text.operation.leftWithout}</p>
      <ul>
        {#each undoing.leftWithout as title, i (i)}<li>{title}</li>{/each}
      </ul>
    {/if}
    {#snippet actions()}
      <Button kind="plain" onclick={() => (undoing = null)}>{text.common.cancel}</Button>
      <Button kind="primary" icon="undo" onclick={undo}>{text.operation.undoYes}</Button>
    {/snippet}
  </Dialog>
{/if}
{#if saving}
  <SaveReport
    {operation}
    onclose={() => (saving = false)}
    onsaved={(path) => {
      saving = false
      savedAs = path
    }}
  />
{/if}

<style>
  .report {
    --column: 720px;
  }
  .report > p {
    margin-block: 8px;
  }
  .actions {
    border-top: 1px solid var(--line);
    padding-top: 14px;
  }
  .actions :global(.link) {
    margin-inline-end: auto;
  }
  .symbol {
    display: flex;
    color: var(--warn);
  }
  .complete {
    color: var(--good);
  }
  details {
    padding-block: 6px;
  }
  summary {
    cursor: pointer;
    color: var(--accent);
  }
  ul,
  ol {
    margin: 6px 0 0;
    padding-left: 17px;
    color: var(--muted);
    font-size: 12.5px;
    max-height: 40vh;
    overflow-y: auto;
  }
</style>
