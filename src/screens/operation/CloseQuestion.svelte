<script lang="ts">
  import { onMount } from 'svelte'
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'

  /** Asks before the window closes during a copy. */
  let answer = $state.raw<((mayClose: boolean) => void) | null>(null)

  onMount(() => {
    const stop = api.onClose(() => {
      if (app.operation?.state !== 'running') return true
      decide(false)
      return new Promise((resolve) => (answer = resolve))
    })
    return () => void stop.then((stop) => stop())
  })

  function decide(mayClose: boolean) {
    answer?.(mayClose)
    answer = null
  }
  async function stopAndClose() {
    try {
      const operation = app.operation
      if (operation?.state === 'running') await api.stopOperation(operation.id)
      decide(true)
    } catch (error) {
      decide(false)
      app.fail(error)
    }
  }
</script>

{#if answer}
  <Dialog title={text.operation.closeTitle} onclose={() => decide(false)}>
    <p>{text.operation.closeText}</p>
    {#snippet actions()}
      <Button kind="plain" onclick={() => decide(false)}>{text.operation.keepCopying}</Button>
      <Button kind="primary" onclick={stopAndClose}>{text.operation.stopAndClose}</Button>
    {/snippet}
  </Dialog>
{/if}
