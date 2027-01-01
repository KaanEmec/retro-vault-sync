<script lang="ts">
  import { onMount, untrack } from 'svelte'
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { isFree } from '../../lib/keys'
  import { text } from '../../lib/text'
  import TaskHead from '../../parts/TaskHead.svelte'
  import Choose from './Choose.svelte'
  import Compare from './Compare.svelte'
  import Matches from './Matches.svelte'
  import Reading from './Reading.svelte'
  import Rules from './Rules.svelte'
  import ScanProblem from './ScanProblem.svelte'
  import Source from './Source.svelte'
  import Summary from './Summary.svelte'
  import What from './What.svelte'
  import { wizard, type ImportPlace } from './wizard.svelte'

  let { place }: { place: ImportPlace } = $props()

  const name = $derived(wizard.path?.split(/[\\/]/).filter(Boolean).at(-1) ?? wizard.path ?? '')
  const steps = $derived(wizard.steps)
  const at = $derived(steps.indexOf(wizard.step))

  $effect(() => {
    // A dropped folder, a system or selected games start again.
    const here = place
    untrack(() => wizard.open(here))
  })
  onMount(() => {
    const stop = api.onTaskProgress((progress) => {
      if (progress.task !== 'scan') return
      wizard.progress = progress
      if (progress.system && !wizard.read.includes(progress.system)) {
        wizard.read = [...wizard.read, progress.system]
      }
    })
    return () => {
      wizard.cancel()
      void stop.then((stop) => stop())
    }
  })

  // A first import also creates the vault, and only an open vault can show a copy.
  $effect(() => {
    const started = wizard.started
    if (started !== null && app.vault?.state === 'open') {
      untrack(() => app.go({ name: 'operation', id: started }))
    }
  })

  function onkeydown(event: KeyboardEvent) {
    if (event.key !== 'Escape' || !isFree(event)) return
    if (wizard.step === 'source' && wizard.reading === 'scan') wizard.cancel()
    else if (wizard.step !== 'source') wizard.back()
    else return
    event.preventDefault()
  }
</script>

<svelte:window {onkeydown} />

<div class="wizard">
  <TaskHead
    title={text.import.title}
    icon="import"
    context={name}
    steps={steps.map((step) => text.import.steps[step])}
    step={at}
    onstep={(i) => wizard.go(steps[i]!)}
  >
    {#if wizard.step === 'source'}
      {#if wizard.reading === 'scan'}
        <Reading {name} />
      {:else if wizard.reading === 'problem'}
        <ScanProblem
          {name}
          path={wizard.path!}
          problem={wizard.problem}
          onback={() => (wizard.reading = 'idle')}
          onretry={() => wizard.scan()}
          onlocate={(configured, folder) => wizard.locate(configured, folder)}
        />
      {:else}
        <Source />
      {/if}
    {:else if wizard.plan && wizard.choices}
      {#if wizard.step === 'what'}
        <What {name} />
      {:else if wizard.step === 'games'}
        <Choose />
      {:else if wizard.step === 'matches'}
        <Matches {name} />
      {:else if wizard.step === 'rules'}
        <Rules />
      {:else if wizard.step === 'compare'}
        <Compare {name} />
      {:else}
        <Summary {name} />
      {/if}
    {/if}
  </TaskHead>
</div>

<style>
  .wizard {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  /* A page: one question, then one or two lists. */
  .wizard :global(.body) {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 16px;
    overflow: auto;
    padding: var(--panel) var(--task-inset);
  }
  .wizard :global(.body > *) {
    flex-shrink: 0;
  }
  .wizard :global(.body h2) {
    font-size: 21px;
  }
  .wizard :global(.lead) {
    margin-top: 3px;
  }
  .wizard :global(.lines) {
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--raised);
    overflow: hidden;
  }
  .wizard :global(.lines > * + *) {
    border-top: 1px solid var(--line);
  }
  .wizard :global(.note) {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--muted);
  }
  @media (max-height: 720px) {
    .wizard :global(.body) {
      padding-block: 16px;
      gap: 12px;
    }
  }
  @media (max-height: 480px) {
    .wizard :global(.body) {
      flex: none;
      overflow: visible;
    }
  }
</style>
