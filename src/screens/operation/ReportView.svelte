<script lang="ts">
  import { app } from '../../lib/app.svelte'
  import { dateTime, number } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { LibraryPart, Report, ReportItem } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Info from '../../parts/Info.svelte'
  import Losses from '../../parts/Losses.svelte'
  import Notice from '../../parts/Notice.svelte'
  import { task } from '../export/task.svelte'
  import SaveReport from './SaveReport.svelte'
  import { headline, isPartial } from './headline'

  let { report }: { report: Report } = $props()

  /** A long list is cut here. The saved report has all of it. */
  const MOST = 100
  const operation = $derived(report.operation)
  const isImport = $derived(operation.kind === 'import')
  const complete = $derived(operation.state === 'done' && !isPartial(report))

  let saving = $state(false)
  let savedAs = $state<string | null>(null)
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

<div class="stage welcome">
  <div class={['symbol', { complete }]}>
    <Icon name={complete ? 'verified' : 'warn'} size={26} />
  </div>
  <div class="kicker">{text.operation.from(operation.place, operation.productName)}</div>
  <h2>{headline(report)}</h2>
  <p>
    {#if isImport && !complete}
      {text.operation.partialText(report.gamesAdded, operation.games)}<br />
    {/if}
    {report.root}
    {#each Object.entries(report.folders) as [part, path] (part)}
      <br />{text.export.parts[part as LibraryPart]} → {path}
    {/each}
  </p>

  {#if report.failed.length}
    <Notice icon="missing" tone="bad" title={text.operation.failed(report.failed.length)}>
      <ul>{@render items(report.failed)}</ul>
    </Notice>
  {/if}
  {#if report.saves}
    <Notice
      icon="shield"
      tone="warn"
      title={text.operation.keepCard}
      text={text.operation.saves(report.saves.files, report.saves.place)}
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
    {#if operation.endedAt}
      <Info name={text.operation.endedAt} value={dateTime(operation.endedAt)} />
    {/if}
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

  {#if savedAs}
    <Notice icon="verified" role="status" title={text.operation.saved} text={savedAs} />
  {/if}
  <div class="actions">
    <Button kind="link" onclick={() => app.go({ name: 'activity' })}>{text.operation.all}</Button>
    <Button icon="doc" onclick={() => (saving = true)}>{text.operation.save}</Button>
    {#if !isImport}
      <Button icon="export" onclick={() => task.again(report)}>{text.export.again}</Button>
    {/if}
    {#if isImport && report.gamesAdded}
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
  .symbol {
    width: 50px;
    height: 50px;
    display: grid;
    place-items: center;
    margin-bottom: 20px;
    color: var(--warn);
    background: color-mix(in srgb, currentColor 11%, var(--bg));
    border-radius: 13px;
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
