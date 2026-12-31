<script lang="ts">
  import { app } from '../../lib/app.svelte'
  import { bytes, number } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { ExportBlocker, ExportPlan, ExportWarning, LocateTarget } from '../../lib/types'
  import ArcadeList from '../../parts/ArcadeList.svelte'
  import Button from '../../parts/Button.svelte'
  import Info from '../../parts/Info.svelte'
  import Locate from '../../parts/Locate.svelte'
  import Notice from '../../parts/Notice.svelte'
  import Tick from '../../parts/Tick.svelte'
  import { inOrder } from './blockers'
  import Conflicts from './Conflicts.svelte'
  import Files from './Files.svelte'
  import Question from './Question.svelte'
  import Room from './Room.svelte'
  import { task } from './task.svelte'

  /** What this export does, with everything the person has to solve or to know first. */
  let { plan }: { plan: ExportPlan } = $props()

  let locating = $state.raw<LocateTarget | null>(null)
  let files = $state<'all' | 'excluded' | null>(null)

  const total = $derived(task.total ?? plan)
  const over = $derived(
    task.planning
      ? total.bytes > plan.freeBytes
      : plan.blockers.some((blocker) => blocker.cause === 'space'),
  )
  const isFull = (path: string) =>
    plan.blockers.some((blocker) => blocker.cause === 'space' && blocker.folder === path)
  const lostEdits = $derived(plan.losses.filter((loss) => loss.kind === 'edit'))
  const warnings = $derived(plan.warnings.filter((warning) => warning.cause !== 'excluded'))
  const media = $derived(
    plan.media.filter((item) => item.supported && !task.leftOut.includes(item.kind)),
  )
  const mediaBytes = $derived(media.reduce((sum, item) => sum + item.bytes, 0))
  const videoBytes = $derived(media.find((item) => item.kind === 'video')?.bytes ?? 0)
  const canStart = $derived(
    ['ready', 'warnings'].includes(plan.outcome) && !task.planning && !task.starting,
  )

  /** The software of a handheld or a server can't be open on this computer. */
  const runsHere = $derived(
    plan.target.runsOn.some((system) => !['card', 'server'].includes(system)),
  )

  const names = ({ examples, games }: ExportWarning) =>
    text.export.affected(examples.map((game) => game.title).join(', '), games - examples.length)

  function showSystemFiles({ examples, locate }: ExportWarning) {
    const file = locate?.kind === 'system_file' ? locate.id : undefined
    const system = examples[0]?.system
    app.go({ name: 'system-files', system, file, exportTarget: plan.target.id })
  }
</script>

{#snippet checkAgain()}
  <Button kind="link" disabled={task.planning} onclick={() => task.replan()}>
    {text.export.checkAgain}
  </Button>
{/snippet}

{#snippet openCopy()}
  <Button
    kind="link"
    onclick={() => app.operation && app.go({ name: 'operation', id: app.operation.id })}
  >
    {text.export.openCopy}
  </Button>
{/snippet}

<!-- Nothing chosen says enough in the heading. Conflicts and risks have their own place below. -->
{#snippet fix(blocker: ExportBlocker)}
  {#if blocker.cause === 'program_open'}
    <Notice
      icon="missing"
      tone="bad"
      title={text.export.closeProgram(blocker.name)}
      text={text.export.programText}
      action={checkAgain}
    />
  {:else if blocker.cause === 'busy'}
    <Notice
      icon="clock"
      tone="bad"
      title={text.export.copyRunning}
      text={text.export.copyRunningText}
      action={openCopy}
    />
  {:else if blocker.cause === 'other_folder'}
    <Notice icon="drive" tone="bad" title={text.export.otherFolder} text={blocker.text} />
  {:else if blocker.cause === 'device_root'}
    <Question
      icon="sd"
      title={text.export.deviceRoot}
      label={text.export.deviceRootText}
      hint={text.export.forExample(blocker.example, blocker.why)}
      button={text.export.use}
      answer={(path) => task.setDeviceRoot(path)}
    />
  {:else if blocker.cause === 'launch_command'}
    <Question
      icon="play"
      title={text.export.launchCommand}
      label={text.export.launchCommandText}
      hint={text.export.forExample(blocker.example, blocker.why)}
      button={text.export.useCommand}
      answer={(command) => task.setLaunchCommand(command)}
    />
  {:else if blocker.cause === 'file_too_large'}
    <Notice
      icon="missing"
      tone="bad"
      title={text.export.tooLarge}
      text={text.export.tooLargeText(blocker.name)}
    />
  {:else if blocker.cause === 'space'}
    <Notice
      icon="missing"
      tone="bad"
      title={text.export.fewer}
      text={videoBytes ? text.export.videoSaves(videoBytes) : text.export.fewerText}
    />
  {/if}
{/snippet}

<aside class="well" aria-busy={task.planning}>
  <div class="kicker">{text.export.summary}</div>
  <div class="between">
    <h3>{text.common.games(total.games)}</h3>
    <b>{task.planning ? text.export.about(total.bytes) : bytes(total.bytes)}</b>
  </div>
  {#if plan.drives.length > 1}
    {#each plan.drives as { path, bytes: size, freeBytes: free } (path)}
      <Room {path} {size} {free} over={isFull(path)} />
    {/each}
  {:else}
    <Room size={total.bytes} free={plan.freeBytes} {over} />
  {/if}

  {#each inOrder(plan.blockers) as blocker (blocker)}{@render fix(blocker)}{/each}

  {#each lostEdits as { field, games, example } (field)}
    <Notice
      icon="warn"
      tone="warn"
      title={field === 'title' || !field ? text.export.editedTitles : text.export.edits(field)}
      text={[
        text.common.games(games),
        example && text.export.example(example.vault, example.destination),
      ]
        .filter(Boolean)
        .join(' · ')}
    />
  {/each}
  {#if plan.conflicts.length}<Conflicts conflicts={plan.conflicts} />{/if}
  {#each warnings as warning (warning.id)}
    <Notice
      icon="warn"
      tone="warn"
      title="{text.export.causes[warning.cause]} · {text.common.games(warning.games)}"
      text={warning.text}
    >
      <p>{names(warning)}</p>
      {#if warning.cause === 'system_file'}
        <Button kind="link" icon="chip" onclick={() => showSystemFiles(warning)}>
          {text.export.showSystemFiles}
        </Button>
      {/if}
      {#snippet action()}
        {#if warning.locate}
          <Button kind="link" onclick={() => (locating = warning.locate)}>
            {text.export.locate}
          </Button>
        {/if}
      {/snippet}
    </Notice>
    <div class="between">
      {#if warning.needsAnswer}
        <Tick
          label={warning.cause === 'system_file'
            ? text.export.continueWithout
            : text.export.continueAnyway}
          checked={task.acceptedRisks.includes(warning.id)}
          ontick={(on) => task.acceptRisk(warning.id, on)}
        />
      {/if}
      <Button kind="link" onclick={() => task.leaveOut(warning)}>{text.export.leaveOut}</Button>
    </div>
  {/each}
  {#if plan.arcadeList}<ArcadeList list={plan.arcadeList} />{/if}
  {#each plan.notices as notice (notice)}<Notice icon="sd" title={notice} />{/each}
  {#if plan.excludedGames}
    <Button kind="link" icon="warn" onclick={() => (files = 'excluded')}>
      {text.export.excludedReview(plan.excludedGames)}
    </Button>
  {/if}

  <section class="part">
    <div class="kicker">{text.export.changes}</div>
    {#if plan.update}
      <Info name={text.remembered.toAdd} value={number(plan.update.addedGames)} />
      <Info name={text.remembered.changed} value={number(plan.update.changedGames)} />
      <Info name={text.remembered.noLonger} value={number(plan.update.leftOver.length)} />
    {/if}
    <Info name={text.export.toCopy} value={number(plan.newGames)} />
    <Info name={text.export.alreadyThere} value={number(plan.games - plan.newGames)} />
    <Info name={text.export.excluded} value={number(plan.excludedGames)} />
    <Info name={text.export.systemFiles} value={number(plan.systemFiles.length)} />
    <Info name={text.export.includedMedia} value={bytes(mediaBytes)} />
  </section>
  <Button kind="link" icon="doc" onclick={() => (files = 'all')}>{text.export.reviewFiles}</Button>
  <p>
    {plan.target.tried
      ? text.export.triedWith(plan.target.tried.version, plan.target.tried.device)
      : text.export.untried}. {runsHere ? text.export.closeFirst(plan.target.productName) : ''}
    {text.export.savesStay}
  </p>
  <div class="actions">
    <Button kind="primary" icon="export" disabled={!canStart} onclick={() => task.start()}>
      {#if task.updating && plan.update}
        {text.remembered.update(plan.update.destination)}
      {:else}
        {task.list !== null && !total.games
          ? text.export.startList
          : text.export.start(total.games)}
      {/if}
    </Button>
  </div>
</aside>

{#if locating}
  <Locate target={locating} exportTarget={plan.target.id} onclose={() => (locating = null)} />
{/if}
{#if files}
  <Files
    {plan}
    only={files === 'excluded' ? 'excluded' : undefined}
    onclose={() => (files = null)}
  />
{/if}
