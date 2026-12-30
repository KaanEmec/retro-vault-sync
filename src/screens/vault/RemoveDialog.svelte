<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { number } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { RemovalPreview } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Info from '../../parts/Info.svelte'
  import { list } from './list.svelte'

  /** `hidden` games are ticked but not in the list right now. */
  interface Props {
    gameIds: number[]
    hidden?: number
    onclose: () => void
  }
  let { gameIds, hidden = 0, onclose }: Props = $props()
  let preview = $state.raw<RemovalPreview | null>(null)

  $effect(() => {
    api.removalPreview(gameIds).then(
      (answer) => (preview = answer),
      (error) => {
        onclose()
        app.fail(error)
      },
    )
  })

  async function remove() {
    const removed = api.removeGames(gameIds)
    onclose()
    try {
      await removed
      list.untick(gameIds)
      list.canUndo = false
    } catch (error) {
      app.fail(error)
    }
  }
</script>

<Dialog title={text.remove.title(gameIds.length)} {onclose}>
  <p>{text.remove.text}</p>
  {#if hidden}<p><strong>{text.remove.hidden(hidden)}</strong></p>{/if}
  <div role="status">
    {#if preview}
      <Info name={text.remove.files} value={text.remove.amount(preview.files, preview.bytes)} />
      <Info name={text.remove.shared} value={number(preview.sharedFiles)} />
    {/if}
  </div>
  {#snippet actions()}
    <Button kind="plain" onclick={onclose}>{text.common.cancel}</Button>
    <Button kind="primary" icon="remove" disabled={!preview} onclick={remove}>
      {text.remove.apply}
    </Button>
  {/snippet}
</Dialog>
