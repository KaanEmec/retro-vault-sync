<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { arrive } from '../../lib/focus'
  import { bytes } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { ImportRoute } from '../../lib/types'
  import ArcadeList from '../../parts/ArcadeList.svelte'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Icon from '../../parts/Icon.svelte'
  import ArtworkQuestion from './ArtworkQuestion.svelte'
  import CollectionBar from './CollectionBar.svelte'
  import Dock from './Dock.svelte'
  import FolderQuestion from './FolderQuestion.svelte'
  import { limitName } from './limit'
  import Line from './Line.svelte'
  import OtherFiles from './OtherFiles.svelte'
  import Others from './Others.svelte'
  import { allKinds, common, ruleName } from './rules'
  import { wizard } from './wizard.svelte'

  /** 2. What do you want from this collection? Everything starts here. */
  let { name }: { name: string } = $props()

  const plan = $derived(wizard.plan!)
  const choices = $derived(wizard.choices!)
  const counts = $derived(wizard.counts)
  const route = $derived(choices.route)
  const limit = $derived(wizard.limit)
  const firstVault = $derived(app.vault?.state !== 'open')
  const noFiles = $derived(wizard.collection?.noGameFiles ?? false)
  let dialog = $state<'files' | null>(null)

  /** Questions about unknown folders. On a part they wait for Choose games. */
  const asked = $derived(
    route === 'everything' && !limit
      ? wizard.groups.filter((group) => wizard.asked.includes(group.id))
      : [],
  )
  const video = $derived(plan.media.find((item) => item.kind === 'video'))
  const withVideos = $derived(wizard.ruleOf('video') !== 'skip')
  /** Back in, videos follow the rule of everything else, if there is one. */
  function setVideos(on: boolean) {
    const others = common(
      allKinds.filter((kind) => kind !== 'video'),
      (kind) => wizard.ruleOf(kind),
    )
    wizard.setRules({ video: !on ? 'skip' : others && others !== 'skip' ? others : 'fill' })
  }
  const otherFiles = $derived(
    plan.systemFiles.length + plan.settings.length + plan.excluded.length > 0,
  )
  const lead = $derived(
    [
      text.import.holds(wizard.groups.length, wizard.games.length, wizard.collection!.lists.length),
      text.import.format(plan.source.productName, plan.source.version),
    ].join(' · '),
  )
  const answers = $derived(
    (['everything', 'part', 'media'] as const).filter((answer) => wizard.routes[answer]),
  )
  const chosen = $derived(wizard.tickedCount)
  const amount: Record<ImportRoute, () => string> = {
    everything: () => text.import.games(counts.new + counts.familiar),
    part: () => (chosen ? text.import.games(chosen) : ''),
    media: () => text.import.games(counts.in_vault),
  }
  const barState = $derived(
    ({ everything: [], part: ['maybe', 'maybe', 'maybe'], media: ['off'] } as const)[route],
  )
  const obstacle = $derived.by(() => {
    if (plan.blockers.includes('space')) {
      return firstVault ? text.import.noSpaceFirst : text.import.noSpaceLater
    }
    const blocker = plan.blockers.find((one) => text.import.blocked[one])
    return blocker && text.import.blocked[blocker]
  })
  /** Only a part asks beside its games. */
  const unanswered = $derived(plan.blockers.includes('question') && route !== 'part')

  async function chooseVault() {
    try {
      const newVaultPath = await api.pickFolder(text.import.whichVault)
      // Answers of Check matches are about the games of the open vault.
      if (newVaultPath) await wizard.update({ newVaultPath, matched: {}, notSame: {} })
    } catch (error) {
      app.fail(error)
    }
  }
</script>

<section class="body">
  <div>
    <h2 {@attach arrive}>{text.import.question(name)}</h2>
    <p class="lead">
      {#if limit}
        {text.import.only(limitName(limit))}
        <Button kind="link" onclick={() => wizard.unlimit()}>{text.import.wholeVault}</Button>
      {:else}
        {lead}
      {/if}
    </p>
    {#if plan.source.evidence.length}
      <p class="muted">{text.import.evidence(...plan.source.evidence)}</p>
    {/if}
  </div>
  <Others others={plan.source.others} />
  <CollectionBar
    parts={[
      {
        count: counts.new,
        tone: 'new',
        label: noFiles ? text.import.bar.notInVault : text.import.bar.new,
        state: barState[0],
      },
      { count: counts.in_vault, tone: 'own', label: text.import.bar.inVault, state: barState[1] },
      {
        count: counts.familiar,
        tone: 'look',
        label: text.import.bar.familiar,
        state: barState[2],
      },
    ]}
  />
  <div class="lines" role="radiogroup" aria-label={text.import.routes}>
    {#each answers as answer (answer)}
      <label class={['answer', { chosen: route === answer }]}>
        <input
          type="radio"
          name="route"
          checked={route === answer}
          onchange={() => wizard.update({ route: answer })}
        />
        <span class="grow">
          <b>{text.import[answer]}</b>
          <small>
            {answer === 'part' && !wizard.collection!.lists.length
              ? text.import.partTextNoLists
              : text.import[`${answer}Text`]}
          </small>
        </span>
        <span class="end">{amount[answer]()}</span>
      </label>
    {/each}
  </div>
  <div class="lines settings" role="group" aria-label={text.import.settings}>
    <div class="kicker">{text.import.settings}</div>
    {#if wizard.databaseArrived}
      <Line icon="stack" title={text.import.databaseArrived} text={text.import.databaseArrivedText}>
        {#snippet end()}
          <Button onclick={() => wizard.scan()}>{text.import.readAgain}</Button>
        {/snippet}
      </Line>
    {/if}
    {#each asked as group (group.id)}<FolderQuestion {group} />{/each}
    {#if route !== 'part'}
      {#each plan.artwork as artwork (artwork.id)}<ArtworkQuestion {artwork} />{/each}
    {/if}
    {#if firstVault}
      <Line
        icon="drive"
        title={text.import.vaultFolder}
        text={plan.vaultPath || text.import.whichVault}
      >
        {#snippet end()}
          <Button icon="folder" onclick={chooseVault}>
            {choices.newVaultPath ? text.import.otherVault : text.import.chooseVault}
          </Button>
        {/snippet}
      </Line>
    {/if}
    {#if wizard.kinds.length}
      <Line
        icon="settings"
        title={text.import.steps.rules}
        text={ruleName(
          choices,
          wizard.kinds.map(({ kind }) => kind),
        )}
      >
        {#snippet end()}
          <Button icon="edit" onclick={() => wizard.editRules()}>{text.import.editRules}</Button>
        {/snippet}
      </Line>
    {/if}
    {#if wizard.kinds.some(({ kind }) => kind === 'video')}
      <label class="answer">
        <Icon name="video" />
        <span class="grow"><b>{text.import.videos}</b></span>
        <span class="end">
          {withVideos ? bytes(video?.bytes ?? 0) : text.import.leftOut}
        </span>
        <input
          type="checkbox"
          role="switch"
          aria-label={text.import.videos}
          checked={withVideos}
          onchange={(event) => setVideos(event.currentTarget.checked)}
        />
      </label>
    {/if}
    {#if plan.unmatched.files}
      <label class="answer">
        <Icon name="image" />
        <span class="grow">
          <b>{text.import.unmatched}</b>
          <small>{text.import.unmatchedText(plan.unmatched.files)}</small>
        </span>
        <span class="end">{bytes(plan.unmatched.bytes)}</span>
        <input
          type="checkbox"
          role="switch"
          aria-label={text.import.unmatched}
          checked={choices.keepUnmatched}
          onchange={(event) => wizard.update({ keepUnmatched: event.currentTarget.checked })}
        />
      </label>
    {/if}
    {#if route === 'everything' && counts.familiar}
      <Line
        icon="changed"
        title={plan.familiarGames
          ? text.import.familiar(plan.familiarGames)
          : text.import.sortedOut}
        text={text.import.familiarText}
      >
        {#snippet end()}
          <Button onclick={() => wizard.check()}>
            {plan.familiarGames ? text.import.checkThem : text.import.lookAgain}
          </Button>
        {/snippet}
      </Line>
    {/if}
    {#if plan.source.support === 'games_only'}
      <Line
        icon="warn"
        tone="warn"
        title={text.import.gamesOnly}
        text={text.import.gamesOnlyText(plan.source.productName, ...plan.source.staysBehind)}
      />
    {/if}
    {#if plan.restoredFiles}
      <Line
        icon="refresh"
        title={text.import.restored(plan.restoredFiles)}
        text={text.import.restoredText}
      />
    {/if}
    {#if otherFiles}
      <Line
        icon="chip"
        title={text.import.otherFiles}
        text={text.import.otherFilesText(
          plan.systemFiles.length,
          plan.settings.length,
          plan.excluded.reduce((sum, item) => sum + item.files, 0),
        )}
      >
        {#snippet end()}
          <Button onclick={() => (dialog = 'files')}>{text.import.show}</Button>
        {/snippet}
      </Line>
    {/if}
    {#if wizard.mediaPath}
      <Line icon="image" title={text.import.mediaFolder} text={text.import.mediaFolderText} />
    {/if}
  </div>
  {#if plan.arcadeList}
    <ArcadeList list={plan.arcadeList} onchange={() => wizard.update({})} />
  {/if}
  {#if plan.source.product === 'skyscraper-cache'}
    <p class="note"><Icon name="verified" />{text.import.skyscraperFound}</p>
    <p class="note"><Icon name="image" />{text.import.skyscraperSmaller}</p>
  {/if}
  {#if plan.saves?.files}
    <p class="note"><Icon name="shield" />{text.import.saves(plan.saves.place)}</p>
    {#if plan.saves.states}
      <label class="answer">
        <Icon name="shield" />
        <span class="grow">
          <b>{text.import.saveStates(plan.saves.states)}</b>
          <small>{text.import.saveStatesText}</small>
        </span>
        <span class="end">{bytes(plan.saves.bytes)}</span>
        <input
          type="checkbox"
          role="switch"
          aria-label={text.import.saveStates(plan.saves.states)}
          checked={!choices.leaveStates}
          onchange={(event) => wizard.update({ leaveStates: !event.currentTarget.checked })}
        />
      </label>
    {/if}
  {/if}
</section>
<Dock {plan}>
  {#snippet left()}<small role="status">{obstacle ?? ''}</small>{/snippet}
  <Button kind="plain" icon="prev" onclick={() => wizard.back()}>{text.import.back}</Button>
  {#if wizard.direct}
    <Button
      kind="primary"
      icon="import"
      disabled={wizard.waiting || plan.blockers.length > 0}
      onclick={() => wizard.start()}
    >
      {text.import.start}
    </Button>
  {:else}
    <Button kind="primary" disabled={unanswered} onclick={() => wizard.next()}>
      {text.import.next}
    </Button>
  {/if}
</Dock>

{#if dialog === 'files'}
  <Dialog title={text.import.otherFiles} onclose={() => (dialog = null)}>
    <OtherFiles {plan} />
  </Dialog>
{/if}

<style>
  .settings:has(.kicker:only-child) {
    display: none;
  }
  .settings > .kicker {
    padding: 8px 14px;
    background: var(--bar);
    margin-bottom: 0;
  }
  .answer {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px 13px;
    min-height: 50px;
    padding: 9px 14px;
    cursor: pointer;
  }
  .answer:hover {
    background: var(--bar);
  }
  .chosen {
    background: var(--tint);
    box-shadow: inset 3px 0 var(--accent);
  }
  .chosen b,
  .chosen .end {
    color: var(--accent);
    font-weight: 650;
  }
  .answer > :global(svg) {
    color: var(--muted);
  }
  .grow {
    flex: 1 1 200px;
  }
  b,
  small {
    display: block;
  }
  b {
    font-weight: 580;
  }
  .end {
    color: var(--muted);
    white-space: nowrap;
  }
  input[type='radio'] {
    accent-color: var(--accent);
    margin: 0;
  }
</style>
