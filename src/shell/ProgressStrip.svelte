<script lang="ts">
  import { api } from '../lib/api'
  import { app } from '../lib/app.svelte'
  import { bytes } from '../lib/format'
  import { text } from '../lib/text'
  import type { Operation } from '../lib/types'
  import Button from '../parts/Button.svelte'
  import Progress from '../parts/Progress.svelte'

  /** Follows the copy while the person is somewhere else. */
  let { operation }: { operation: Operation } = $props()

  const running = $derived(operation.state === 'running')
  const title = $derived.by(() => {
    if (!running) return text.progress.stopped(operation.place)
    return operation.kind === 'import'
      ? text.progress.importing(operation.place)
      : text.progress.exporting(operation.place)
  })
  const done = $derived(`${bytes(operation.doneBytes)} / ${bytes(operation.totalBytes)}`)
</script>

<section aria-label={text.progress.copying}>
  <b>{title}</b>
  <div class="bar">
    <Progress label={title} value={operation.doneBytes} total={operation.totalBytes} />
  </div>
  <small>{operation.stage ? `${text.progress[operation.stage]} · ` : ''}{done}</small>
  {#if running}
    <Button kind="link" onclick={() => api.stopOperation(operation.id).catch((e) => app.fail(e))}>
      {text.progress.stop}
    </Button>
  {/if}
  <Button kind="link" onclick={() => app.go({ name: 'operation', id: operation.id })}>
    {text.progress.open}
  </Button>
</section>

<style>
  section {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px 14px;
    padding: 6px var(--pad);
    background: var(--tint);
    border-bottom: 1px solid var(--line);
    font-size: 12px;
  }
  .bar {
    flex: 1;
    min-width: 90px;
  }
</style>
