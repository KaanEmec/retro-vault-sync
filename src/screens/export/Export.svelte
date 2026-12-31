<script lang="ts">
  import { untrack } from 'svelte'
  import { app } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import TaskHead from '../../parts/TaskHead.svelte'
  import Destination from './Destination.svelte'
  import Review from './Review.svelte'
  import { task, type ExportPlace } from './task.svelte'

  let { place }: { place: ExportPlace } = $props()
  const copying = $derived(app.operation?.state)
  const listName = $derived(app.summary?.gameLists.find((list) => list.id === task.list)?.name)

  $effect(() => {
    // The summary is new after every change of the library, such as a located BIOS file.
    void app.summary
    // A copy that ends lets this one start.
    void copying
    const here = place
    untrack(() => void task.open(here))
  })
</script>

<TaskHead
  title={listName ? text.export.listTitle(listName) : text.export.title}
  steps={text.export.steps}
  step={task.step === 'review' ? 1 : 0}
/>
{#if task.step === 'review'}<Review />{:else}<Destination />{/if}
