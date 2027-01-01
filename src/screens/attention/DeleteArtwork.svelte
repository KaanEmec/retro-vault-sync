<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { number } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { Question, RemovalPreview } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Info from '../../parts/Info.svelte'

  interface Props {
    questions: Question[]
    ondelete: () => void
    onclose: () => void
  }
  let { questions, ondelete, onclose }: Props = $props()
  const t = text.attention
  let preview = $state.raw<RemovalPreview | null>(null)

  $effect(() => {
    api.artworkPreview(questions.map(({ id }) => id)).then(
      (answer) => (preview = answer),
      (error) => {
        onclose()
        app.fail(error)
      },
    )
  })
</script>

<Dialog title={t.deleteTitle(questions.length)} {onclose}>
  <p>{t.deleteText}</p>
  <div role="status">
    {#if preview}
      <Info name={text.remove.files} value={text.remove.amount(preview.files, preview.bytes)} />
      {#if preview.sharedFiles}
        <Info name={text.remove.shared} value={number(preview.sharedFiles)} />
      {/if}
    {/if}
  </div>
  {#snippet actions()}
    <Button kind="plain" onclick={onclose}>{text.common.cancel}</Button>
    <Button kind="primary" icon="remove" disabled={!preview} onclick={ondelete}>
      {t.deleteApply}
    </Button>
  {/snippet}
</Dialog>
