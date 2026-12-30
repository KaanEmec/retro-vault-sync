<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import type { Tag } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import TextField from '../../parts/TextField.svelte'
  import { list } from './list.svelte'

  /** Renames or deletes the tag whose games are shown. */
  let { tag, onclose }: { tag: Tag; onclose: () => void } = $props()
  const t = text.manageTag

  // The vault shows another tag, or none, before a change is done.
  // svelte-ignore state_referenced_locally
  const { id, name: before } = tag
  let name = $state(before)
  const wanted = $derived(name.trim())
  /** Another tag that has this name already. */
  const twin = $derived(
    app.summary?.tags.find(
      (other) => other.id !== id && other.name.toLowerCase() === wanted.toLowerCase(),
    ),
  )

  async function rename() {
    const into = twin
    onclose()
    try {
      await api.renameTag(id, wanted)
      if (into) app.go({ name: 'vault', games: { kind: 'tag', tag: into.id } })
    } catch (error) {
      app.fail(error)
    }
  }
  function remove() {
    onclose()
    app.go({ name: 'vault', games: { kind: 'all' } })
    void list.change(api.deleteTag(id))
  }
</script>

<Dialog title={t.title(before)} {onclose}>
  <TextField label={t.name} bind:value={name} hint={twin && t.merge(twin.name)} />
  <p>{t.deleteText(tag.games)}</p>
  {#snippet actions()}
    <Button icon="remove" onclick={remove}>{t.delete}</Button>
    <Button kind="primary" icon="check" disabled={!wanted || wanted === before} onclick={rename}>
      {t.rename}
    </Button>
  {/snippet}
</Dialog>
