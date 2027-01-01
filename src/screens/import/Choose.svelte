<script lang="ts">
  import { arrive } from '../../lib/focus'
  import { bytes, number } from '../../lib/format'
  import { text } from '../../lib/text'
  import Button from '../../parts/Button.svelte'
  import Icon from '../../parts/Icon.svelte'
  import SearchField from '../../parts/SearchField.svelte'
  import Select from '../../parts/Select.svelte'
  import SystemMark from '../../parts/SystemMark.svelte'
  import Tick from '../../parts/Tick.svelte'
  import ArtworkQuestion from './ArtworkQuestion.svelte'
  import Dock from './Dock.svelte'
  import FolderQuestion from './FolderQuestion.svelte'
  import GameList from './GameList.svelte'
  import SystemSelect from './SystemSelect.svelte'
  import { wizard } from './wizard.svelte'

  /** 3. Only a part: systems, lists and games are three views of one selection. Selecting adds,
   *  filters only narrow the view. */
  type View = 'systems' | 'lists' | 'games'
  let view = $state<View>('systems')
  let search = $state('')
  let system = $state<string | null>(null)
  let list = $state<string | null>(null)
  /** The folder whose system is being changed. */
  let changing = $state<string | null>(null)
  let newOnly = $state(false)

  const games = $derived(wizard.games)
  const inScope = $derived(new Set(games.map((game) => game.id)))
  /** Lists hold only games within the limit, and a list without them is left out. */
  const lists = $derived(
    wizard
      .collection!.lists.map((one) => ({
        ...one,
        name: one.name || text.import.favourites,
        games: one.games.filter((id) => inScope.has(id)),
      }))
      .filter((one) => one.games.length),
  )
  const views = $derived<View[]>(
    lists.length ? ['systems', 'lists', 'games'] : ['systems', 'games'],
  )
  const words = $derived(search.trim().toLowerCase())
  /** Every word in the title or the file name, in any order, as the engine searches. */
  const terms = $derived(words.split(/\s+/).filter(Boolean))
  const shown = $derived.by(() => {
    const members = list === null ? null : new Set(lists.find((one) => one.id === list)?.games)
    return games.filter(
      (game) =>
        (system === null || game.group === system) &&
        (!members || members.has(game.id)) &&
        (!newOnly || game.status === 'new') &&
        (!terms.length ||
          terms.every((term) => `${game.title} ${game.file}`.toLowerCase().includes(term))),
    )
  })
  const picked = $derived(wizard.tickedCount)
  /** An unknown folder is asked for only when its games are chosen. */
  const questions = $derived(
    wizard.groups.filter(
      (group) =>
        wizard.asked.includes(group.id) && wizard.share(wizard.byGroup.get(group.id) ?? []),
    ),
  )
  const missing = $derived(wizard.plan!.blockers.includes('question'))

  /** Escape closes Change system, then empties the search and the filters, then goes back. */
  function onkeydown(event: KeyboardEvent) {
    if (event.key !== 'Escape' || event.defaultPrevented) return
    if (changing) changing = null
    else if (search) search = ''
    else if (view === 'games' && (system !== null || list !== null || newOnly)) {
      system = list = null
      newOnly = false
    } else return
    event.preventDefault()
  }
</script>

{#snippet amount(some: number, all: number)}
  <span class="n">
    {#if some && some < all}<b>{text.import.ofAll(some, all)}</b>{:else}{number(all)}{/if}
  </span>
{/snippet}

<svelte:window onkeydowncapture={onkeydown} />

<section class="body">
  <h2 {@attach arrive}>{text.import.choose}</h2>
  <div class="toolbar">
    <div class="tabs" role="group" aria-label={text.import.views.label}>
      {#each views as id (id)}
        <button
          type="button"
          aria-pressed={view === id}
          onclick={() => {
            view = id
            search = ''
          }}
        >
          {text.import.views[id]}
        </button>
      {/each}
    </div>
    <SearchField label={text.import.search} value={search} onsearch={(value) => (search = value)} />
    {#if view === 'games'}
      <Select
        label={text.import.columns.system}
        value={system}
        options={[
          { value: null, label: text.import.allSystems },
          ...wizard.groups.map((group) => ({ value: group.id, label: group.name })),
        ]}
        onchoose={(value) => (system = value)}
      />
      {#if lists.length}
        <Select
          label={text.import.columns.list}
          value={list}
          options={[
            { value: null, label: text.import.allLists },
            ...lists.map((one) => ({ value: one.id, label: one.name })),
          ]}
          onchoose={(value) => (list = value)}
        />
      {/if}
      <Tick label={text.import.newOnly} checked={newOnly} ontick={(on) => (newOnly = on)} />
    {/if}
  </div>

  {#if questions.length || wizard.plan!.artwork.length}
    <div class={['lines', { missing }]}>
      {#each questions as group (group.id)}<FolderQuestion {group} />{/each}
      {#each wizard.plan!.artwork as artwork (artwork.id)}<ArtworkQuestion {artwork} />{/each}
    </div>
  {/if}
  {#if view === 'games'}
    <GameList games={shown} />
  {:else if view === 'lists'}
    <div class="lines lists" role="group" aria-label={text.import.views.lists}>
      {#each lists.filter((one) => one.name.toLowerCase().includes(words)) as one (one.id)}
        {const some = $derived(wizard.share(one.games))}
        <label class="row">
          <Tick
            bare
            label={text.import.select(one.name)}
            checked={some > 0 && some === one.games.length}
            partly={some > 0 && some < one.games.length}
            ontick={(on) => wizard.tick(one.games, on)}
          />
          <Icon name={one.id === 'favourites' ? 'star' : 'stack'} />
          <b class="grow">{one.name}</b>
          {@render amount(some, one.games.length)}
        </label>
      {/each}
    </div>
  {:else}
    <div class="lines" role="group" aria-label={text.import.views.systems}>
      <div class="row head" aria-hidden="true">
        <span class="mark"></span>
        <span class="grow">{text.import.columns.system}</span>
        <span class="n">{text.import.columns.inVault}</span>
        <span class="n">{text.import.columns.size}</span>
        <span class="n">{text.import.columns.games}</span>
        <span></span>
      </div>
      {#each wizard.groups.filter((group) => group.name
            .toLowerCase()
            .includes(words) || group.folder.toLowerCase().includes(words)) as group (group.id)}
        {const all = $derived(wizard.byGroup.get(group.id) ?? [])}
        {const some = $derived(wizard.share(all))}
        <div class="row">
          <label class="pick">
            <Tick
              bare
              label={text.import.select(group.name)}
              checked={some > 0 && some === all.length}
              partly={some > 0 && some < all.length}
              ontick={(on) =>
                wizard.tick(
                  all.map((game) => game.id),
                  on,
                )}
            />
            <SystemMark system={group.system ?? group.folder} />
            <b class="grow">{group.name}</b>
            <span class="n muted">{group.existingGames || ''}</span>
            <span class="n muted">{group.bytes ? bytes(group.bytes) : ''}</span>
            {@render amount(some, all.length)}
          </label>
          <Button
            kind="icon"
            icon="edit"
            label={text.import.changeSystem(group.folder)}
            aria-expanded={changing === group.id}
            onclick={() => (changing = changing === group.id ? null : group.id)}
          />
          {#if changing === group.id}
            <div class="change">
              <SystemSelect {group} onchosen={() => (changing = null)} />
            </div>
          {/if}
        </div>
      {/each}
    </div>
  {/if}
</section>
<Dock plan={picked ? wizard.plan : null}>
  {#snippet left()}
    {#if picked}
      <b role="status">{text.import.selected(picked)}</b>
      {#if wizard.plan!.along.length}
        <span class="muted">{text.import.alongCount(wizard.plan!.along.length)}</span>
      {/if}
      <Button
        kind="link"
        onclick={() =>
          wizard.tick(
            games.map((game) => game.id),
            false,
          )}
      >
        {text.common.clear}
      </Button>
    {:else}
      <span class="muted" role="status">{text.import.nothingSelected}</span>
      <Button
        kind="link"
        onclick={() =>
          wizard.tick(
            games.map((game) => game.id),
            true,
          )}
      >
        {text.import.selectEverything}
      </Button>
    {/if}
  {/snippet}
  <small role="status">{missing ? text.import.blocked.question : ''}</small>
  <Button kind="plain" icon="prev" onclick={() => wizard.back()}>{text.import.back}</Button>
  <Button kind="primary" disabled={!picked || missing} onclick={() => wizard.next()}>
    {text.import.next}
  </Button>
</Dock>

<style>
  .lines.missing {
    border-inline-start: 3px solid var(--warn);
  }
  small[role='status'] {
    color: var(--warn);
  }
  .toolbar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
  }
  .toolbar :global(label:has(input[type='search'])) {
    flex: 1 1 150px;
  }
  .tabs {
    display: inline-flex;
    padding: 2px;
    background: var(--soft);
    border-radius: var(--radius);
  }
  .tabs button {
    min-height: var(--compact);
    padding: 0 14px;
    color: var(--muted);
  }
  .tabs [aria-pressed='true'] {
    background: var(--raised);
    color: var(--accent);
    font-weight: 650;
  }
  .row {
    display: grid;
    grid-template-columns: 18px 62px minmax(0, 1fr) 96px 80px 120px 32px;
    gap: 12px;
    align-items: center;
    min-height: 40px;
    padding: 0 14px;
    cursor: pointer;
  }
  .lists .row {
    grid-template-columns: 18px 18px minmax(0, 1fr) 120px;
  }
  .row:hover {
    background: var(--bar);
  }
  .row:has(:global(input:checked)) {
    background: var(--tint);
    box-shadow: inset 3px 0 var(--accent);
  }
  .head {
    min-height: 34px;
    background: var(--bar);
    color: var(--muted);
    font-size: 12px;
    cursor: default;
  }
  .head .mark {
    grid-column: span 2;
  }
  b {
    font-weight: 550;
  }
  .n {
    text-align: right;
  }
  .row > :global(svg) {
    color: var(--muted);
  }
  .pick {
    display: contents;
  }
  .change {
    grid-column: 3 / -1;
    padding-bottom: 8px;
  }
  @media (max-width: 760px) {
    .row {
      grid-template-columns: 18px 56px minmax(0, 1fr) 84px 32px;
    }
    .pick > :nth-child(4),
    .pick > :nth-child(5),
    .head > :nth-child(3),
    .head > :nth-child(4) {
      display: none;
    }
  }
</style>
