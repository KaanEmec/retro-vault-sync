<script lang="ts">
  import { arrive } from '../../lib/focus'
  import { text } from '../../lib/text'
  import type { ExportPlan } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import ChangesBack from './ChangesBack.svelte'
  import Notice from '../../parts/Notice.svelte'
  import Tick from '../../parts/Tick.svelte'
  import { firstBlocker } from './blockers'
  import GameLists from './GameLists.svelte'
  import ListReview from './ListReview.svelte'
  import SavesBack from './SavesBack.svelte'
  import Summary from './Summary.svelte'
  import Systems from './Systems.svelte'
  import { task } from './task.svelte'

  const plan = $derived(task.plan)
  /** Kinds the new games have. A kind that was left out keeps its line. */
  const media = $derived(plan?.media.filter((item) => item.files > 0) ?? [])

  /** Whether the export can start, and otherwise what to do first. */
  function answer(plan: ExportPlan): string {
    const blocker = firstBlocker(plan.blockers)
    switch (blocker?.cause) {
      case undefined:
        if (plan.outcome === 'up_to_date') return text.export.upToDate
        return plan.outcome === 'warnings' ? text.export.warnings : text.export.ready
      case 'program_open':
        return text.export.closeProgram(blocker.name)
      case 'busy':
        return text.export.copyRunning
      case 'file_too_large':
        return text.export.tooLarge
      case 'space':
        return text.export.over(blocker.missingBytes, blocker.folder)
      case 'nothing_chosen':
        if (plan.gameLists.some((list) => list.id === task.list && list.place) && !task.selected) {
          return text.export.listNone
        }
        return task.selected ? text.export.noneEligible : text.export.noneChosen
      default:
        return text.export.reviewFirst
    }
  }
</script>

<div class="stage plan">
  <div class="heading">
    <div>
      <h2 {@attach arrive} aria-live="polite">
        {plan ? answer(plan) : (task.problem?.title ?? text.export.checking)}
      </h2>
      <p>
        {task.target?.name} → {task.path}
        {#each task.apart as { part, path } (part)}
          <br />{text.export.parts[part]} → {path}
        {/each}
      </p>
    </div>
    <Button kind="plain" icon="prev" onclick={() => task.changeDestination()}>
      {text.export.changeDestination}
    </Button>
  </div>
  {#if task.problem}
    <Notice icon="missing" tone="bad" title={task.problem.title} text={task.problem.text}>
      {#snippet action()}
        <Button kind="link" disabled={task.planning} onclick={() => task.replan()}>
          {text.export.checkAgain}
        </Button>
      {/snippet}
    </Notice>
  {/if}
  <div class="split">
    <div>
      {#if task.list === null}
        <Systems />
      {:else if plan}
        <ListReview {plan} />
      {/if}
      {#if plan}
        <section class="part">
          <div class="kicker">{text.export.media}</div>
          {#each media as { kind, files, bytes, supported } (kind)}
            <div class="between kind">
              <Tick
                label={text.media[kind]}
                checked={supported && !task.leftOut.includes(kind)}
                disabled={!supported}
                ontick={(on) => task.tickMedia(kind, on)}
              />
              <small>
                {supported ? text.export.mediaSize(kind, files, bytes) : text.export.vaultOnly}
              </small>
            </div>
          {:else}
            <p>{text.export.noMedia}</p>
          {/each}
        </section>
        <GameLists {plan} />
        {#if plan.update?.changesBack}
          <ChangesBack destination={plan.update.destination} back={plan.update.changesBack} />
        {/if}
        {#if plan.update?.saves}
          <SavesBack destination={plan.update.destination} saves={plan.update.saves} />
        {/if}
      {/if}
    </div>
    {#if plan}
      <Summary {plan} />
    {:else if task.planning && task.total}
      <div class="well" aria-busy="true">
        <div class="kicker">{text.export.summary}</div>
        <div class="between">
          <h3>{text.common.games(task.total.games)}</h3>
          <b>{text.export.about(task.total.bytes)}</b>
        </div>
      </div>
    {/if}
  </div>
</div>

<style>
  .plan {
    padding-block: 24px;
  }
  .plan > :global(*) {
    max-width: 1042px;
  }
  .kind {
    margin: 10px 0;
  }
</style>
