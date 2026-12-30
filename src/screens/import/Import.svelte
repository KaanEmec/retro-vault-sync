<script lang="ts">
  import { onMount, untrack } from 'svelte'
  import { api } from '../../lib/api'
  import { app, type Place } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import type { ImportChoices, ImportPlan, TaskProgress } from '../../lib/types'
  import TaskHead from '../../parts/TaskHead.svelte'
  import ChooseSource from './ChooseSource.svelte'
  import Review from './Review.svelte'
  import Scan from './Scan.svelte'
  import ScanProblem from './ScanProblem.svelte'

  let { place }: { place: Extract<Place, { name: 'import' }> } = $props()

  let step = $state<'choose' | 'scan' | 'problem' | 'review'>('choose')
  let path = $state<string | null>(null)
  let mediaPath = $state<string | null>(null)
  /** Where the folders are that the source's settings name. */
  let folders = $state.raw<Record<string, string>>({})
  let progress = $state.raw<TaskProgress | null>(null)
  let problem = $state.raw<unknown>(null)
  let plan = $state.raw<ImportPlan | null>(null)

  const name = $derived(path?.split(/[\\/]/).filter(Boolean).at(-1) ?? path ?? '')

  /** Only the latest scan may change the screen. */
  let turn = 0
  let ending: Promise<unknown> = Promise.resolve()

  /** `kept` are choices for the same source, made before it is read once more. */
  async function scan(kept?: ImportChoices) {
    if (step === 'scan') cancel()
    const mine = ++turn
    step = 'scan'
    progress = null
    // The engine reads one source at a time.
    await ending
    if (mine !== turn) return
    const result = api.scanSource({
      path: path!,
      mediaPath,
      ...(Object.keys(folders).length && { folders }),
    })
    ending = result.catch(() => {})
    try {
      const found = await result
      const next = kept ? await api.planImport(found.scanId, kept) : found
      if (mine !== turn) return
      plan = next
      step = 'review'
    } catch (error) {
      if (mine !== turn) return
      problem = error
      step = 'problem'
    }
  }

  /** Another source has its own folders. */
  function scanNew() {
    folders = {}
    void scan()
  }
  function locate(configured: string, folder: string) {
    folders = { ...folders, [configured]: folder }
    void scan()
  }

  function cancel() {
    turn++
    step = 'choose'
    api.cancelTask('scan').catch((error) => app.fail(error))
  }

  onMount(() => {
    const stop = api.onTaskProgress((next) => {
      if (next.task === 'scan') progress = next
    })
    return () => {
      if (step === 'scan') cancel()
      void stop.then((stop) => stop())
    }
  })
  $effect(() => {
    // Something was dropped on the window.
    const dropped = place.path
    if (!dropped) return
    untrack(() => {
      path = dropped
      mediaPath = null
      scanNew()
    })
  })
</script>

<TaskHead title={text.import.title} steps={text.import.steps} step={step === 'review' ? 1 : 0} />
{#if step === 'choose'}
  <ChooseSource bind:path bind:mediaPath {name} onscan={scanNew} />
{:else if step === 'scan'}
  <Scan {name} {progress} oncancel={cancel} />
{:else if step === 'problem'}
  <ScanProblem
    {name}
    path={path!}
    {problem}
    onback={() => (step = 'choose')}
    onretry={() => scan()}
    onlocate={locate}
  />
{:else if plan}
  <Review
    first={plan}
    {name}
    withMedia={mediaPath !== null}
    onback={() => (step = 'choose')}
    onlist={scan}
  />
{/if}
