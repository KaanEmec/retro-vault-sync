<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import TextField from '../../parts/TextField.svelte'
  import Tick from '../../parts/Tick.svelte'
  import { list } from './list.svelte'

  interface Props {
    gameIds: number[]
    /** Title of a single game. */
    name?: string
    onclose: () => void
  }
  let { gameIds, name, onclose }: Props = $props()

  /** How many of these games have a tag, by its id. `null` until the engine has answered. */
  let assigned = $state.raw<Map<number, number> | null>(null)
  /** Tags to give to all or take from all. The others stay as they are. */
  let draft = $state<Record<string, boolean>>({})
  let added = $state('')

  const tags = $derived(app.summary?.tags ?? [])
  const wanted = $derived.by(() => {
    const typed = added.trim()
    // The spelling of a tag that exists wins.
    const same = tags.find((tag) => tag.name.toLowerCase() === typed.toLowerCase())
    const names = Object.keys(draft).filter((tag) => draft[tag])
    return [...new Set(typed ? [...names, same?.name ?? typed] : names)]
  })
  const unwanted = $derived(
    Object.keys(draft).filter((tag) => !draft[tag] && !wanted.includes(tag)),
  )
  const ready = $derived(assigned !== null && wanted.length + unwanted.length > 0)

  $effect(() => {
    api.tagsOf(gameIds).then(
      (own) => (assigned = new Map(own.map((tag) => [tag.id, tag.games]))),
      (error) => {
        onclose()
        app.fail(error)
      },
    )
  })

  function choose(tag: string, games: number, ticked: boolean) {
    // Back to how it is now is no change.
    if (games === (ticked ? gameIds.length : 0)) delete draft[tag]
    else draft[tag] = ticked
  }

  const note = (tag: string, games: number) => {
    if (tag in draft) return draft[tag] ? text.tags.add : text.tags.remove
    if (games === gameIds.length) return text.tags.assigned
    return games ? text.tags.some(games, gameIds.length) : ''
  }

  function apply() {
    if (!ready) return
    void list.change(api.changeTags(gameIds, wanted, unwanted))
    onclose()
  }
</script>

<Dialog title={text.tags.title} {onclose}>
  <p>{name ?? text.vault.someSelected(gameIds.length)}</p>
  {#if assigned}
    {#each tags as { id, name: tag } (id)}
      {const games = $derived(assigned.get(id) ?? 0)}
      <div class="tag">
        <Tick
          label={tag}
          checked={draft[tag] ?? games === gameIds.length}
          partly={!(tag in draft) && games > 0 && games < gameIds.length}
          ontick={(ticked) => choose(tag, games, ticked)}
        />
        <small>{note(tag, games)}</small>
      </div>
    {/each}
  {/if}
  <TextField
    label={text.tags.new}
    placeholder={text.tags.newHint}
    maxlength={24}
    bind:value={added}
    onkeydown={(event) => event.key === 'Enter' && apply()}
  />
  <p>{text.tags.note}</p>
  {#snippet actions()}
    <Button kind="plain" onclick={onclose}>{text.common.cancel}</Button>
    <Button kind="primary" icon="check" disabled={!ready} onclick={apply}>{text.tags.apply}</Button>
  {/snippet}
</Dialog>

<style>
  .tag {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    min-height: 40px;
    border-bottom: 1px solid var(--line);
  }
  .tag > :global(label) {
    flex: 1;
    padding-block: 10px;
  }
</style>
