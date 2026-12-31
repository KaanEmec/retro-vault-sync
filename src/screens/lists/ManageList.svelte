<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { errorText, text } from '../../lib/text'
  import type { GameList } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import TextField from '../../parts/TextField.svelte'

  /** Renames or deletes a list. Its games stay in the vault either way. */
  let { list, onclose }: { list: GameList; onclose: () => void } = $props()
  const t = text.lists

  // svelte-ignore state_referenced_locally
  const { id, name: before } = list
  let name = $state(before)
  let error = $state<string>()
  const wanted = $derived(name.trim())

  async function rename() {
    try {
      await api.renameGameList(id, wanted)
      onclose()
    } catch (refused) {
      error = errorText(refused).text
    }
  }
  async function remove() {
    onclose()
    try {
      await api.deleteGameList(id)
      app.place = { name: 'lists' }
    } catch (error) {
      app.fail(error)
    }
  }
</script>

<Dialog title={t.manageTitle(before)} {onclose}>
  <TextField label={t.name} bind:value={name} {error} oninput={() => (error = undefined)} />
  <p>{t.deleteText}</p>
  {#snippet actions()}
    <Button icon="remove" onclick={remove}>{t.delete}</Button>
    <Button kind="primary" icon="check" disabled={!wanted || wanted === before} onclick={rename}>
      {t.rename}
    </Button>
  {/snippet}
</Dialog>
