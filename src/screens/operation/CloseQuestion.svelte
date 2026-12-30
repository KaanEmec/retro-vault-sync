<script lang="ts">
  import { onMount } from 'svelte'
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import { drafts } from '../details/EditDetails.svelte'

  /** Asks before the window closes during a copy, or with details that nobody saved. Those are
   *  asked about here and not in their dialog, which is gone while the drive is. */
  type Subject = 'draft' | 'copy'
  let question = $state.raw<{ about: Subject; answer: (mayClose: boolean) => void } | null>(null)

  onMount(() => {
    const stop = api.onClose(
      async () =>
        (!drafts.size || (await ask('draft'))) &&
        (app.operation?.state !== 'running' || (await ask('copy'))),
    )
    return () => void stop.then((stop) => stop())
  })

  function ask(about: Subject): Promise<boolean> {
    decide(false)
    return new Promise((answer) => (question = { about, answer }))
  }
  function decide(mayClose: boolean) {
    question?.answer(mayClose)
    question = null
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

{#if question?.about === 'draft'}
  <Dialog title={text.editDetails.discardTitle} onclose={() => decide(false)}>
    <p>{text.editDetails.discardAll([...drafts.values()].map(({ title }) => title).join(', '))}</p>
    {#snippet actions()}
      <Button kind="plain" onclick={() => decide(false)}>{text.editDetails.keep}</Button>
      <Button kind="primary" icon="remove" onclick={() => decide(true)}>
        {text.editDetails.discardAndClose}
      </Button>
    {/snippet}
  </Dialog>
{:else if question}
  <Dialog title={text.operation.closeTitle} onclose={() => decide(false)}>
    <p>{text.operation.closeText}</p>
    {#snippet actions()}
      <Button kind="plain" onclick={() => decide(false)}>{text.operation.keepCopying}</Button>
      <Button kind="primary" onclick={stopAndClose}>{text.operation.stopAndClose}</Button>
    {/snippet}
  </Dialog>
{/if}
