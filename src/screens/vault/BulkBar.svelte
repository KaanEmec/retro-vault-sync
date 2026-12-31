<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Row from '../../parts/Row.svelte'
  import { find } from '../find/words'
  import NewList from '../lists/NewList.svelte'
  import ChooseDialog from './ChooseDialog.svelte'
  import { list } from './list.svelte'
  import RemoveDialog from './RemoveDialog.svelte'
  import SystemDialog from './SystemDialog.svelte'
  import TagDialog from './TagDialog.svelte'

  let dialog = $state<'tags' | 'more' | 'system' | 'remove' | 'list' | 'choose' | null>(null)
  const games = $derived(app.selected.size)
  const change = $derived(list.canUndo ? app.summary?.lastChange : null)
  const isChoice = $derived(change?.action === 'choices')
  const said = $derived(
    change
      ? (isChoice && list.said) || text.vault.changed[change.action](change.games)
      : list.saidBack,
  )
  let bar = $state<HTMLElement>()
  const close = () => (dialog = null)

  async function undo() {
    if (!isChoice) return list.undo()
    // Its button goes, and the one that closes the line stays.
    bar?.querySelector<HTMLElement>('button:last-of-type')?.focus()
    await list.undo(text.choose.appliedBack)
  }

  function setFavorite(favorite: boolean) {
    void list.change(api.setFavorite([...app.selected], favorite))
    close()
  }
</script>

<!-- Both texts stay in the page while empty, so that screen readers announce what appears. -->
<div class={['bulk', { filled: said }]} bind:this={bar}>
  <span role="status">{said}</span>
  {#if said}
    {#if change}
      <Button kind="link" icon="undo" onclick={undo}>{text.common.undo}</Button>
    {/if}
    <Button
      kind="icon"
      icon="close"
      label={text.common.close}
      onclick={() => {
        list.canUndo = false
        list.saidBack = ''
      }}
    />
  {/if}
</div>
<div class={['bulk', { filled: games }]}>
  <b role="status">{games ? text.vault.selected(games, list.hidden) : ''}</b>
  {#if games}
    <Button kind="link" icon="tag" onclick={() => (dialog = 'tags')}>{text.vault.tagSome}</Button>
    <Button kind="link" onclick={() => (dialog = 'more')}>{text.vault.more}</Button>
    <Button
      kind="link"
      icon="export"
      onclick={() => app.go({ name: 'export', games: [...app.selected] })}
    >
      {text.vault.exportSelected}
    </Button>
    <Button
      kind="link"
      icon="import"
      onclick={() => app.go({ name: 'import', limit: { games: [...app.selected] } })}
    >
      {text.vault.addMedia}
    </Button>
    <Button
      kind="link"
      icon="search"
      onclick={() => app.go({ name: 'find', games: [...app.selected], scope: 'ticked' })}
    >
      {find.fromTicked}
    </Button>
    <Button kind="link" onclick={() => list.untickAll()}>{text.common.clear}</Button>
  {/if}
</div>

{#if dialog === 'tags'}
  <TagDialog gameIds={[...app.selected]} onclose={close} />
{:else if dialog === 'more'}
  <Dialog title={text.vault.someSelected(games)} onclose={close}>
    <Row
      icon="star"
      title={text.vault.addFavorites}
      text={text.vault.addFavoritesText}
      onclick={() => setFavorite(true)}
    />
    <Row
      icon="star"
      title={text.vault.dropFavorites}
      text={text.vault.dropFavoritesText}
      onclick={() => setFavorite(false)}
    />
    <Row
      icon="list"
      title={text.vault.makeList}
      text={text.vault.makeListText}
      onclick={() => (dialog = 'list')}
    />
    <Row
      icon="image"
      title={text.choose.menu}
      text={text.choose.menuText}
      onclick={() => (dialog = 'choose')}
    />
    <Row
      icon="folder"
      title={text.vault.changeSystem}
      text={text.vault.changeSystemText}
      onclick={() => (dialog = 'system')}
    />
    <Row
      icon="remove"
      title={text.vault.remove}
      text={text.vault.removeText}
      onclick={() => (dialog = 'remove')}
    />
  </Dialog>
{:else if dialog === 'system'}
  <SystemDialog gameIds={[...app.selected]} onclose={close} />
{:else if dialog === 'choose'}
  <ChooseDialog gameIds={[...app.selected]} onclose={close} />
{:else if dialog === 'list'}
  <NewList games={[...app.selected]} onclose={close} />
{:else if dialog === 'remove'}
  <RemoveDialog gameIds={[...app.selected]} hidden={list.hidden} onclose={close} />
{/if}

<style>
  .bulk {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px 12px;
    font-size: 12px;
    background: var(--tint);
  }
  .filled {
    padding: 6px var(--pad);
  }
  .filled + .filled {
    border-top: 1px solid var(--line);
  }
  .bulk > :first-child {
    margin-right: auto;
  }
</style>
