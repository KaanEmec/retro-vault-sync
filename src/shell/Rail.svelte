<script lang="ts">
  import { app, type Games, type Place } from '../lib/app.svelte'
  import { number } from '../lib/format'
  import type { IconName } from '../lib/icons'
  import { systemMark } from '../lib/systems'
  import { text } from '../lib/text'
  import type { LibrarySummary } from '../lib/types'
  import Icon from '../parts/Icon.svelte'

  /** `open` matters only in a narrow window, where the rail hides behind a button. */
  let { summary, open }: { summary: LibrarySummary; open: boolean } = $props()

  const isHere = (place: Place) => {
    const here = app.place
    if (place.name !== here.name) return false
    if (place.name !== 'vault' || here.name !== 'vault') return true
    return JSON.stringify(place.games) === JSON.stringify(here.games)
  }
  const games = (games: Games): Place => ({ name: 'vault', games })
</script>

{#snippet item(place: Place, label: string, icon: IconName | null, count?: number, system?: string)}
  {const here = $derived(isHere(place))}
  <button
    type="button"
    class={{ here, lists: place.name === 'lists' }}
    aria-current={here ? 'page' : undefined}
    onclick={() => app.go(place)}
  >
    {#if icon}<Icon name={icon} />{/if}
    {#if system}<i style:background="var(--mark-{systemMark(system).colour})"></i>{/if}
    <span>{label}</span>
    {#if count}<small>{number(count)}</small>{/if}
  </button>
{/snippet}

<nav class={{ open }} aria-label={text.shell.main}>
  {@render item(games({ kind: 'all' }), text.shell.allGames, 'stack', summary.games)}
  {@render item(games({ kind: 'favorites' }), text.shell.favorites, 'star', summary.favorites)}
  {@render item({ name: 'attention' }, text.shell.attention, 'warn', summary.problems)}
  {@render item({ name: 'system-files' }, text.shell.systemFiles, 'chip')}
  <div class="collections">
    {#if summary.systems.length}
      <h2 class="kicker">{text.shell.systems}</h2>
      {#each summary.systems as { id, name, games: count } (id)}
        {@render item(games({ kind: 'system', system: id }), name, null, count, id)}
      {/each}
    {/if}
    {@render item({ name: 'lists' }, text.shell.gameLists, 'list', summary.gameLists.length)}
    {#if summary.tags.length}
      <h2 class="kicker">{text.shell.tags}</h2>
      {#each summary.tags as tag (tag.id)}
        {@render item(games({ kind: 'tag', tag: tag.id }), tag.name, 'tag', tag.games)}
      {/each}
    {/if}
  </div>
  <div class="lower">
    {@render item({ name: 'activity' }, text.shell.activity, 'clock')}
    {@render item({ name: 'settings' }, text.shell.settings, 'settings')}
  </div>
</nav>

<style>
  nav {
    display: flex;
    flex-direction: column;
    gap: 3px;
    flex: 0 0 clamp(193px, 17.6cqw, 236px);
    padding: 12px 9px;
    overflow-y: auto;
    background: var(--bar);
    border-right: 1px solid var(--line);
  }
  .collections {
    display: contents;
  }
  @media (min-width: 881px) and (min-height: 540px) {
    .collections {
      display: block;
      overflow-y: auto;
      padding: 3px;
      margin: 0 -3px;
      min-height: 100px;
      scrollbar-width: thin;
      scroll-padding-block: calc(var(--control) + 8px);
    }
    /* Keep Game lists between systems and tags, even as either list grows. */
    .lists {
      position: sticky;
      inset-block: 0;
      margin-top: 8px;
    }
    .lists:not(.here, :hover) {
      background: var(--bar);
    }
  }
  .kicker {
    margin: 17px 10px 6px;
    line-height: 1.4;
  }
  button {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: var(--control);
    padding: 6px 10px;
    text-align: left;
    font-weight: 485;
    flex: none;
  }
  button > :global(svg) {
    color: var(--muted);
  }
  i {
    width: 7px;
    height: 7px;
    margin: 0 5px 0 4px;
    border-radius: 50%;
    flex: none;
  }
  span {
    flex: 1;
  }
  small {
    font-size: 11px;
  }
  .here {
    background: var(--tint);
    box-shadow: inset 3px 0;
    color: var(--accent);
  }
  .here :is(small, span),
  .here > :global(svg) {
    color: inherit;
  }
  .here span {
    font-weight: 625;
  }
  .lower {
    margin-top: auto;
    padding-top: 8px;
    flex: none;
  }
  .lower::before {
    content: '';
    display: block;
    border-top: 1px solid var(--line);
    margin-bottom: 10px;
  }
  @media (pointer: coarse) {
    button {
      min-height: 40px;
    }
  }
  @media (max-width: 1050px) {
    nav {
      flex-basis: 182px;
      padding-inline: 7px;
    }
    button {
      font-size: 12px;
      gap: 6px;
      padding-inline: 7px;
    }
  }
  @media (max-width: 880px) {
    nav {
      display: none;
    }
    nav.open {
      display: grid;
      grid-template-columns: repeat(3, minmax(0, 1fr));
      flex: 0 1 auto;
      max-height: 60%;
      border-right: 0;
      border-bottom: 1px solid var(--line);
    }
    .open .kicker {
      grid-column: 1 / -1;
      margin-top: 5px;
    }
    .open .lower {
      display: contents;
    }
    .open .lower::before {
      display: none;
    }
  }
  @media (max-width: 500px) {
    nav.open {
      grid-template-columns: 1fr 1fr;
    }
  }
</style>
