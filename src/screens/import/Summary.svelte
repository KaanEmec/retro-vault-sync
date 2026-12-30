<script lang="ts">
  import { app } from '../../lib/app.svelte'
  import { arrive } from '../../lib/focus'
  import { text } from '../../lib/text'
  import { bytes } from '../../lib/format'
  import Button from '../../parts/Button.svelte'
  import Info from '../../parts/Info.svelte'
  import CollectionBar from './CollectionBar.svelte'
  import Dock from './Dock.svelte'
  import Line from './Line.svelte'
  import RulesDialog, { kindName, ruleName } from './RulesDialog.svelte'
  import { wizard } from './wizard.svelte'

  /** 6. Every choice once more before anything is copied, each with a way to change it. */
  let { name }: { name: string } = $props()

  const plan = $derived(wizard.plan!)
  const choices = $derived(wizard.choices!)
  const route = $derived(choices.route)
  let rules = $state(false)

  const files = $derived(plan.media.reduce((sum, item) => sum + item.files, 0))
  const systems = $derived(
    new Set(wizard.games.filter((game) => wizard.isTicked(game.id)).map((game) => game.group)).size,
  )
  const confirmed = $derived(Object.keys(choices.matched).length)
  const later = $derived(plan.unanswered + (route === 'media' ? plan.familiarGames : 0))
  const stay = $derived(Math.max(0, wizard.games.length - plan.newGames - plan.existingGames))
  const blocked = $derived(
    plan.blockers.includes('space')
      ? app.vault?.state === 'open'
        ? text.import.noSpaceLater
        : text.import.noSpaceFirst
      : (plan.blockers.map((one) => text.import.blocked[one]).find(Boolean) ?? ''),
  )

  /** Switches to Only a part. */
  function chooseFrom() {
    void wizard.update({ route: 'part' })
    wizard.go('games')
  }
</script>

{#snippet change(label: string, onclick: () => void)}
  <Button kind="link" aria-label={label} {onclick}>{text.import.change}</Button>
{/snippet}

<section class="body">
  <div>
    <h2 {@attach arrive}>
      {route === 'media'
        ? text.import.enrich(plan.existingGames)
        : text.import.ready(plan.newGames)}
    </h2>
    <p class="lead">{text.import.nothingYet}</p>
  </div>
  <CollectionBar
    parts={[
      { count: plan.newGames, tone: 'new', label: text.import.summaryBar.new },
      { count: plan.existingGames, tone: 'own', label: text.import.summaryBar.known },
      { count: stay, tone: 'none', label: text.import.summaryBar.stay(name) },
    ]}
  />
  <div class="lines" role="group" aria-label={text.import.summary}>
    {#if route === 'part'}
      <Line icon="stack" title={text.import.systems(systems)} text={text.import.yourSelection}>
        {#snippet end()}{@render change(text.import.changeSelection, () =>
            wizard.go('games'),
          )}{/snippet}
      </Line>
    {/if}
    <Line
      icon="image"
      title={text.import.files(files)}
      text={plan.filledDetails ? text.import.filled(plan.filledDetails) : undefined}
    >
      {#if plan.media.length}
        <div class="kinds">
          {#each plan.media as item (item.kind)}
            <Info
              name={kindName(item.kind)}
              value={text.import.kindFiles(item.files, bytes(item.bytes))}
            />
          {/each}
        </div>
      {/if}
    </Line>
    {#if plan.along.length}
      <Line
        icon="link"
        title={text.import.alongCount(plan.along.length)}
        text={text.import.alongNames(...plan.along)}
      />
    {/if}
    {#if plan.existingGames}
      <Line
        icon="refresh"
        title={ruleName(
          choices,
          plan.kinds.map(({ kind }) => kind),
        )}
        text={plan.replaced ? text.import.replaced(plan.replaced) : text.import.nothingReplaced}
      >
        {#snippet end()}{@render change(text.import.changeRule, () => (rules = true))}{/snippet}
      </Line>
    {/if}
    {#if plan.editsKept}
      <Line icon="edit" title={text.import.edits(plan.editsKept)} text={text.import.editsText} />
    {/if}
    {#if route === 'media' && confirmed}
      <Line icon="check" title={text.import.confirmed(confirmed)} text={text.import.confirmedText}>
        {#snippet end()}{@render change(text.import.changeMatches, () =>
            wizard.go('matches'),
          )}{/snippet}
      </Line>
    {/if}
    {#if route !== 'media' && plan.familiarGames}
      <Line
        icon="changed"
        title={text.import.familiar(plan.familiarGames)}
        text={text.import.familiarText}
      >
        {#snippet end()}
          <Button kind="link" onclick={() => wizard.check()}>{text.import.checkThem}</Button>
        {/snippet}
      </Line>
    {/if}
    {#if route === 'media' && plan.notInVault && !wizard.limit && !wizard.collection?.noGameFiles}
      <Line
        icon="stack"
        title={text.import.notInVault(plan.notInVault)}
        text={text.import.notInVaultText(name)}
      >
        {#snippet end()}
          <Button kind="link" onclick={chooseFrom}>{text.import.chooseFrom}</Button>
        {/snippet}
      </Line>
    {/if}
    {#if later}
      <Line icon="unknown" title={text.import.questions(later)} text={text.import.questionsText} />
    {/if}
    {#if plan.saves && route !== 'media'}
      <Line
        icon="shield"
        title={text.import.savesStay(plan.saves.place)}
        text={text.import.keepCard}
      />
    {/if}
  </div>
</section>
<Dock {plan}>
  {#snippet left()}<small role="status">{blocked}</small>{/snippet}
  <Button kind="plain" icon="prev" onclick={() => wizard.back()}>{text.import.back}</Button>
  <Button
    kind="primary"
    icon="import"
    disabled={wizard.waiting || plan.blockers.length > 0}
    onclick={() => wizard.start()}
  >
    {text.import.start}
  </Button>
</Dock>

{#if rules}<RulesDialog onclose={() => (rules = false)} />{/if}

<style>
  .kinds {
    max-width: 360px;
    margin-top: 6px;
  }
</style>
