<script lang="ts">
  import { onMount, untrack } from 'svelte'
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { arrive } from '../../lib/focus'
  import { bytes, number } from '../../lib/format'
  import { text } from '../../lib/text'
  import type {
    ImportBlocker,
    ImportChoices,
    ImportGroupChoice,
    ImportPlan,
    System,
  } from '../../lib/types'
  import ArcadeList from '../../parts/ArcadeList.svelte'
  import Button from '../../parts/Button.svelte'
  import Info from '../../parts/Info.svelte'
  import Notice from '../../parts/Notice.svelte'
  import GroupChoice from './GroupChoice.svelte'
  import OtherFiles from './OtherFiles.svelte'

  interface Props {
    /** The plan of the scan, before any choice. It says which folders are questions. */
    first: ImportPlan
    name: string
    withMedia: boolean
    onback: () => void
    /** Reads the source again, because the arcade list is another one. */
    onlist: (choices: ImportChoices) => void
  }
  let { first, name, withMedia, onback, onlist }: Props = $props()

  let plan = $state.raw(untrack(() => first))
  let choices = $state.raw(untrack(() => first.choices))
  let systems = $state.raw<System[]>([])
  let waiting = $state(false)
  let starting = $state(false)
  let started = $state<number | null>(null)

  const blocked = (blocker: ImportBlocker) => plan.blockers.includes(blocker)
  const firstVault = $derived(app.vault?.state !== 'open')
  const missingBytes = $derived(plan.neededBytes - plan.freeBytes)
  const openQuestions = $derived(
    choices.groups.filter((group) => group.included && group.system === null).length,
  )
  const headline = $derived.by(() => {
    if (openQuestions) return text.import.question(openQuestions)
    if (blocked('space')) return text.import.moreSpace(missingBytes)
    if (plan.newGames) return text.import.ready(plan.newGames)
    if (plan.restoredFiles) return text.import.repair(plan.restoredFiles)
    return plan.existingGames ? text.import.known : text.import.nothing
  })
  const obstacle = $derived(
    plan.blockers.map((blocker) => text.import.blocked[blocker]).find(Boolean),
  )
  /** Questions come first and keep their place after the answer. */
  const groups = $derived(
    first.groups
      .map((group, i) => ({
        asked: group.system === null,
        suggestion: group.suggestion,
        group: plan.groups.find(({ id }) => id === group.id) ?? group,
        choice: choices.groups.find(({ id }) => id === group.id) ?? first.choices.groups[i]!,
      }))
      .sort((a, b) => Number(b.asked) - Number(a.asked)),
  )

  onMount(async () => {
    try {
      systems = await api.allSystems()
    } catch (error) {
      app.fail(error)
    }
  })

  /** Shows a choice at once. Numbers follow when the engine has them. */
  async function change(next: Partial<ImportChoices>) {
    const asked = (choices = { ...choices, ...next })
    waiting = true
    try {
      const answer = await api.planImport(plan.scanId, asked)
      if (asked === choices) plan = answer
    } catch (error) {
      if (asked !== choices) return
      choices = plan.choices
      app.fail(error)
    } finally {
      if (asked === choices || choices === plan.choices) waiting = false
    }
  }
  const changeGroup = (choice: ImportGroupChoice) =>
    change({ groups: choices.groups.map((group) => (group.id === choice.id ? choice : group)) })

  async function chooseVault() {
    try {
      const newVaultPath = await api.pickFolder(text.import.whichVault)
      if (newVaultPath) await change({ newVaultPath })
    } catch (error) {
      app.fail(error)
    }
  }

  async function start() {
    waiting = starting = true
    try {
      started = (await api.startImport(plan.scanId, choices)).id
    } catch (error) {
      app.fail(error)
      starting = false
      // The engine checked again. The new plan says what is in the way.
      await change({})
    }
  }
  // A first import also creates the vault, and only an open vault can show a copy.
  $effect(() => {
    if (started !== null && !firstVault) app.go({ name: 'operation', id: started })
  })
  const copying = $derived(app.operation?.state === 'running')
  $effect(() => {
    if (!copying) untrack(() => blocked('busy') && void change({}))
  })
</script>

<div class="stage">
  <div class="heading">
    <div aria-live="polite">
      <h2 {@attach arrive}>{headline}</h2>
      <p>{name} · {plan.source.productName}</p>
    </div>
    <Button kind="plain" icon="prev" onclick={onback}>{text.import.change}</Button>
  </div>
  <div class="split">
    <div>
      {#if plan.source.support === 'games_only'}
        <Notice
          icon="warn"
          tone="warn"
          title={text.import.gamesOnly}
          text={text.import.gamesOnlyText(plan.source.productName)}
        >
          <ul>
            {#each plan.source.staysBehind as item (item)}<li>{item}</li>{/each}
          </ul>
        </Notice>
      {/if}
      <section class="part">
        <div class="kicker">{text.import.gamesFound}</div>
        {#each groups as { group, choice, asked, suggestion } (group.id)}
          <GroupChoice {group} {choice} {asked} {suggestion} {systems} onchange={changeGroup} />
        {/each}
        <Info name={text.import.format}>
          {plan.source.productName}
          {plan.source.version}
        </Info>
        {#if plan.source.evidence.length}
          <Info name={text.import.evidence} value={plan.source.evidence.join(', ')} />
        {/if}
      </section>
      {#if plan.arcadeList}
        <ArcadeList list={plan.arcadeList} onchange={() => onlist(choices)} />
      {/if}
      {#if !plan.gameDatabase}
        <Notice icon="doc" title={text.import.noDatabase} text={text.import.noDatabaseText} />
      {/if}
      <OtherFiles
        {plan}
        includeVideos={choices.includeVideos}
        onvideos={(includeVideos) => change({ includeVideos })}
      />
      {#if plan.saves}
        <Notice
          icon="shield"
          tone="warn"
          title={text.import.keepCard}
          text={text.import.saves(plan.saves.files, plan.saves.place)}
        />
      {/if}
      {#if withMedia}
        <Notice icon="image" title={text.import.mediaMatches} text={text.import.mediaMatchesText} />
      {/if}
    </div>

    <aside class="well">
      <div class="kicker">{text.import.destination}</div>
      <small>{text.import.vaultFolder}</small>
      {#if app.vault?.state === 'open'}<h3>{app.vault.vault.name}</h3>{/if}
      <p>{plan.vaultPath || text.import.whichVault}</p>
      {#if firstVault}
        <div class="choose">
          <Button icon="folder" onclick={chooseVault}>
            {choices.newVaultPath ? text.import.otherVault : text.import.chooseVault}
          </Button>
        </div>
      {/if}
      <section class="part plan" aria-busy={waiting}>
        <div class="kicker">{text.import.plan}</div>
        <Info name={text.import.newGames} value={number(plan.newGames)} />
        <Info name={text.import.existing} value={number(plan.existingGames)} />
        {#if plan.leftOutGames}
          <Info name={text.import.leftOut} value={number(plan.leftOutGames)} />
        {/if}
        {#if plan.restoredFiles}
          <Info name={text.import.restored} value={number(plan.restoredFiles)} />
        {/if}
        <Info
          name={text.import.space}
          value={openQuestions && !plan.newGames
            ? text.import.chooseSystem
            : bytes(plan.neededBytes)}
        />
        {#if plan.vaultPath}<Info name={text.import.free} value={bytes(plan.freeBytes)} />{/if}
      </section>
      {#if blocked('space')}
        <Notice
          icon="missing"
          tone="bad"
          title={text.import.noSpace}
          text={firstVault ? text.import.noSpaceFirst : text.import.noSpaceLater}
        />
      {/if}
      <p role="status">{obstacle ?? text.import.promise}</p>
      <div class="actions">
        {#if starting}
          <Button icon="pause" onclick={() => api.cancelTask('copy').catch((e) => app.fail(e))}>
            {text.progress.stop}
          </Button>
        {/if}
        <Button
          kind="primary"
          icon="import"
          disabled={waiting || plan.blockers.length > 0}
          onclick={start}
        >
          {text.import.start}
        </Button>
      </div>
    </aside>
  </div>
</div>

<style>
  ul {
    margin: 6px 0 0;
    padding-left: 17px;
    color: var(--muted);
    font-size: 12.5px;
  }
  .choose {
    margin-top: 11px;
  }
  small + h3 {
    margin-top: 6px;
  }
</style>
