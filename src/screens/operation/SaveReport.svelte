<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import type { Operation } from '../../lib/types'
  import Dialog from '../../parts/Dialog.svelte'
  import Row from '../../parts/Row.svelte'

  interface Props {
    operation: Operation
    onclose: () => void
    onsaved: (path: string) => void
  }
  let { operation, onclose, onsaved }: Props = $props()

  async function save(anonymous: boolean) {
    try {
      const day = operation.startedAt.slice(0, 10)
      const path = await api.pickSaveFile(
        text.operation.save,
        text.operation.fileName(operation.kind, day),
      )
      if (!path) return
      await api.saveReport(operation.id, path, anonymous)
      onsaved(path)
    } catch (error) {
      onclose()
      app.fail(error)
    }
  }
</script>

<Dialog title={text.operation.save} {onclose}>
  <p>{text.operation.saveText}</p>
  <Row
    icon="doc"
    title={text.operation.full}
    text={text.operation.fullText}
    onclick={() => save(false)}
  />
  <Row
    icon="shield"
    title={text.operation.anonymous}
    text={text.operation.anonymousText}
    onclick={() => save(true)}
  />
</Dialog>
