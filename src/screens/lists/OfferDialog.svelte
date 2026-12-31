<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { errorText, text } from '../../lib/text'
  import type { ListOffer } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import TextField from '../../parts/TextField.svelte'

  /** A collection that an imported source had: a list of it after a yes. */
  let { offer, onclose }: { offer: ListOffer; onclose: () => void } = $props()
  const t = text.lists

  // svelte-ignore state_referenced_locally
  let name = $state(offer.name)
  let error = $state<string>()

  async function accept() {
    try {
      const id = await api.acceptListOffer(offer.sourceId, offer.name, name)
      onclose()
      app.place = { name: 'lists', list: id }
    } catch (refused) {
      error = errorText(refused).text
    }
  }
  async function decline() {
    onclose()
    try {
      await api.declineListOffer(offer.sourceId, offer.name)
    } catch (error) {
      app.fail(error)
    }
  }
</script>

<Dialog title={t.offerTitle(offer.name)} {onclose}>
  <p>{t.offerFrom(offer.source)}</p>
  <ol>
    {#each offer.games as game (game.id)}
      <li>{game.title} <small>· {app.systemName(game.system)}</small></li>
    {/each}
  </ol>
  {#if offer.unresolved.length}
    <p>{t.unresolved(offer.unresolved.length)}</p>
    <ul>
      <!-- A collection can name the same missing file twice. -->
      {#each offer.unresolved as entry, at (at)}<li class="mono">{entry}</li>{/each}
    </ul>
  {/if}
  <TextField label={t.name} bind:value={name} {error} oninput={() => (error = undefined)} />
  <p><small>{t.declineText}</small></p>
  {#snippet actions()}
    <Button onclick={decline}>{t.decline}</Button>
    <Button kind="primary" icon="check" disabled={!name.trim()} onclick={accept}>
      {t.accept}
    </Button>
  {/snippet}
</Dialog>

<style>
  ol,
  ul {
    margin: 8px 0 14px;
    padding-left: 22px;
  }
  li {
    overflow-wrap: anywhere;
  }
</style>
