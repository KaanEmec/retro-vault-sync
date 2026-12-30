<script lang="ts">
  import { onMount } from 'svelte'
  import { api } from '../../lib/api'
  import { app, type Place } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import type { Operation, Report } from '../../lib/types'
  import Copying from './Copying.svelte'
  import ReportView from './ReportView.svelte'
  import { headline, percent } from './headline'

  /** One import or export: how far it is, or what it did. */
  let { place }: { place: Extract<Place, { name: 'operation' }> } = $props()

  let report = $state.raw<Report | null>(null)
  /** Newer than the report while something happens. */
  let latest = $state.raw<Operation | null>(null)
  const operation = $derived(latest?.id === place.id ? latest : report?.operation)
  const phase = $derived(operation?.state)
  const open = $derived(phase === 'running' || phase === 'interrupted')

  onMount(() => {
    const stop = api.onOperation((next) => {
      if (next.id === place.id) latest = next
    })
    return () => void stop.then((stop) => stop())
  })
  /** Undo changes the report too. */
  let changes = $state(0)
  $effect(() => {
    // Every new state changes the report.
    void latest?.state
    void changes
    let current = true
    api.report(place.id).then(
      (answer) => current && (report = answer),
      (error) => app.fail(error),
    )
    return () => (current = false)
  })

  // Screen readers hear about the progress every ten seconds, and once how it ended.
  let announcement = $state('')
  $effect(() => {
    if (phase !== 'running') return
    const timer = setInterval(() => {
      if (operation) announcement = text.operation.announce(percent(operation))
    }, 10_000)
    return () => clearInterval(timer)
  })
  $effect(() => {
    if (phase === 'interrupted') announcement = text.operation.title.stopped
    else if (report && !open && report.operation.state === phase) announcement = headline(report)
  })
</script>

<p class="sr-only" role="status">{announcement}</p>
{#if operation && open}
  <Copying {operation} root={report?.root} />
{:else if report && report.operation.state === phase}
  <ReportView {report} onchanged={() => changes++} />
{/if}
