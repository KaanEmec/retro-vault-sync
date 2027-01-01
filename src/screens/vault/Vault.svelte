<script lang="ts">
  import { untrack } from 'svelte'
  import { app } from '../../lib/app.svelte'
  import { isFree } from '../../lib/keys'
  import { text } from '../../lib/text'
  import type { MediaType } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Icon from '../../parts/Icon.svelte'
  import SearchField from '../../parts/SearchField.svelte'
  import Select from '../../parts/Select.svelte'
  import GameDetails from '../details/GameDetails.svelte'
  import BulkBar from './BulkBar.svelte'
  import FilterLine from './FilterLine.svelte'
  import GameTable from './GameTable.svelte'
  import ManageTag from './ManageTag.svelte'
  import { list, type VaultPlace } from './list.svelte'
  import ViewSwitch from './ViewSwitch.svelte'

  let { place }: { place: VaultPlace } = $props()

  const summary = $derived(app.summary!)
  const system = $derived(place.games.kind === 'system' ? place.games.system : null)
  const tag = $derived.by(() => {
    const { games } = place
    return games.kind === 'tag' ? summary.tags.find((tag) => tag.id === games.tag) : undefined
  })
  let managing = $state(false)
  const title = $derived.by(() => {
    const { games } = place
    if (games.kind === 'system') return app.systemName(games.system)
    if (games.kind === 'tag') return tag?.name ?? ''
    if (games.kind === 'favorites') return text.shell.favorites
    return games.kind === 'import' ? text.shell.lastImport : text.shell.allGames
  })
  let typing: ReturnType<typeof setTimeout> | undefined
  const wide = $derived(app.layout === 'grid')
  /** The wide grid shows details only on demand, starting with a kind of media if one was chosen. */
  let opened = $state.raw<{ media?: MediaType } | null>(null)
  let table = $state<ReturnType<typeof GameTable>>()
  /** Steps of the list's width for its styles and those of its parts: `w645` when it is at most
   *  645px wide. Container queries can't do it: at page zoom WebKitGTK misjudges the width of a
   *  container sized by its parent. Rules use `:where(.w645)`, as weak as a container query. */
  let listWidth = $state(0)
  const steps = $derived(
    Object.fromEntries(
      [848, 728, 645, 605, 521, 480, 405, 355].map((px) => [
        `w${px}`,
        listWidth > 0 && listWidth <= px,
      ]),
    ),
  )

  $effect(() => {
    // The summary is new after every change of the library.
    void summary
    const here = place
    untrack(() => {
      // What was typed for another list isn't searched here.
      if (here !== list.place) clearTimeout(typing)
      void list.open(here)
    })
  })

  function search(value: string) {
    clearTimeout(typing)
    typing = setTimeout(() => void list.narrow({ search: value }), 120)
  }

  function clear() {
    clearTimeout(typing)
    void list.clear()
  }

  function onkeydown(event: KeyboardEvent) {
    const inSearch = (event.target as HTMLElement).matches?.('input[type=search]')
    if (event.key === 'Escape' && list.narrowed && (inSearch || isFree(event))) {
      event.preventDefault()
      clear()
    } else if (isFree(event) || (inSearch && event.key === 'ArrowDown')) {
      table?.move(event)
    }
  }
</script>

<svelte:window {onkeydown} />

<div class={['work', { panel: app.layout === 'panel' }]}>
  <section class={['listing', steps]} aria-label={title} bind:clientWidth={listWidth}>
    <div class="bar">
      <div class="narrow-nav">
        <Select
          label={text.shell.systems}
          value={system}
          options={[
            { value: null, label: text.shell.allSystems },
            ...summary.systems.map(({ id, name }) => ({ value: id, label: name })),
          ]}
          onchoose={(id) =>
            app.go({ name: 'vault', games: id ? { kind: 'system', system: id } : { kind: 'all' } })}
        />
        <Button kind="link" icon="chip" onclick={() => app.go({ name: 'system-files' })}>
          {text.shell.systemFiles}
        </Button>
        <Button kind="link" icon="warn" onclick={() => app.go({ name: 'attention' })}>
          {text.shell.review(summary.problems)}
        </Button>
      </div>
      <div class="title">
        <h2>{title}</h2>
        <small aria-live="polite">{text.vault.summary(list.total, list.bytes)}</small>
        {#if system}
          <Button
            kind="icon"
            icon="import"
            label={text.vault.addMediaFor(title)}
            onclick={() => app.go({ name: 'import', limit: { system } })}
          />
          <Button
            kind="icon"
            icon="chip"
            label={text.vault.systemFilesFor(title)}
            onclick={() => app.go({ name: 'system-files', system })}
          />
        {/if}
        {#if tag}
          <Button
            kind="icon"
            icon="edit"
            label={text.manageTag.open(tag.name)}
            onclick={() => (managing = true)}
          />
        {/if}
        <ViewSwitch />
      </div>
      <div class="search">
        {#key place}
          <SearchField label={text.vault.search} value={list.search} onsearch={search} />
        {/key}
        <Button
          icon="filter"
          aria-expanded={list.filtersOpen}
          onclick={() => (list.filtersOpen = !list.filtersOpen)}
        >
          {list.filterCount ? text.vault.filtersOn(list.filterCount) : text.vault.filters}
        </Button>
      </div>
      {#if list.filtersOpen}<FilterLine {summary} tagShown={place.games.kind !== 'tag'} />{/if}
    </div>
    <BulkBar />
    {#if list.total}
      <GameTable
        bind:this={table}
        single={system !== null}
        {wide}
        label={title}
        onopen={(media) => (opened = { media })}
      />
    {:else if list.loaded}
      <div class="blank">
        {#if list.narrowed}
          <Icon name="search" size={27} />
          <b role="status">{text.vault.noMatch}</b>
          <Button onclick={clear}>
            {list.filterCount ? text.vault.clearFilters : text.vault.clearSearch}
          </Button>
        {:else if summary.games}
          <Icon name="stack" size={27} />
          <b>{text.vault.noGames}</b>
        {:else}
          <Icon name="stack" size={27} />
          <b>{text.vault.empty}</b>
          <Button icon="import" onclick={() => app.go({ name: 'import' })}>
            {text.vault.importGames}
          </Button>
          <Button kind="link" onclick={() => app.go({ name: 'start' })}>
            {text.vault.otherVault}
          </Button>
        {/if}
      </div>
    {/if}
  </section>
  {#if list.total && list.focusedId !== null}
    {#if !wide}
      <GameDetails gameId={list.focusedId} layout={app.layout === 'panel' ? 'bottom' : 'side'} />
    {:else if opened}
      <Dialog title={text.details.label} width={800} onclose={() => (opened = null)}>
        <GameDetails gameId={list.focusedId} layout="dialog" media={opened.media} />
      </Dialog>
    {/if}
  {/if}
</div>
{#if managing && tag}<ManageTag {tag} onclose={() => (managing = false)} />{/if}

<style>
  /* In a very low window, such as at 200% zoom, the whole place scrolls. */
  .work {
    flex: 1 0 0;
    display: flex;
    min-height: 354px;
  }
  .panel {
    flex-direction: column;
    min-height: 550px;
  }
  .listing {
    /* Sizes in cqw inside the list, such as --pad, follow its width. */
    container-type: inline-size;
    flex: 1;
    display: flex;
    flex-direction: column;
    min-height: 0;
    /* Filters and the bulk actions can wrap onto several lines in a short window. */
    overflow: auto;
  }
  /* The details scroll before they cover the list. */
  .panel .listing {
    min-height: 310px;
  }
  .bar {
    padding: 14px var(--pad) 12px;
  }
  .title,
  .search,
  .narrow-nav {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }
  .title {
    min-height: var(--control);
    margin-bottom: 10px;
  }
  .narrow-nav {
    display: none;
    justify-content: space-between;
    margin-bottom: 10px;
  }
  .blank {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    min-height: 170px;
    color: var(--muted);
  }
  @media (max-width: 880px) {
    .narrow-nav {
      display: flex;
    }
  }
  @media (max-width: 675px) {
    /* The list keeps its height, and the details follow under it at theirs. */
    .work {
      flex: 1 0 auto;
      flex-direction: column;
      min-height: 0;
    }
    .listing,
    .panel .listing {
      flex: 1 0 auto;
      min-height: 0;
      overflow: visible;
    }
    .bar {
      padding-block: 8px;
    }
    .title,
    .narrow-nav {
      margin-bottom: 6px;
    }
  }
  :where(.w355) .search :global(label) {
    flex-basis: 100%;
  }
</style>
