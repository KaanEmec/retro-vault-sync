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
    class={{
      here,
      section: place.name === 'vault' && app.place.name === 'vault',
      warn: place.name === 'attention',
    }}
    title={label}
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
  <div class="places">
    {@render item(games({ kind: 'all' }), text.shell.allGames, 'stack', summary.games)}
    {@render item({ name: 'lists' }, text.shell.gameLists, 'list', summary.gameLists.length)}
    {@render item({ name: 'attention' }, text.shell.attention, 'warn', summary.problems)}
    {@render item({ name: 'system-files' }, text.shell.systemFiles, 'chip')}
    <div class="lower">
      {@render item({ name: 'activity' }, text.shell.activity, 'clock')}
      {@render item({ name: 'settings' }, text.shell.settings, 'settings')}
    </div>
  </div>
  {#if app.place.name === 'vault'}
    <div class="collections">
      {@render item(games({ kind: 'favorites' }), text.shell.favorites, 'star', summary.favorites)}
      {#if summary.systems.length}
        <h2 class="kicker">{text.shell.systems}</h2>
        {#each summary.systems as { id, name, games: count } (id)}
          {@render item(games({ kind: 'system', system: id }), name, null, count, id)}
        {/each}
      {/if}
      {#if summary.tags.length}
        <h2 class="kicker">{text.shell.tags}</h2>
        {#each summary.tags as tag (tag.id)}
          {@render item(games({ kind: 'tag', tag: tag.id }), tag.name, 'tag', tag.games)}
        {/each}
      {/if}
    </div>
  {/if}
</nav>

<style>
  nav {
    display: contents;
  }
  .places,
  .lower,
  button {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .places {
    grid-area: 1 / 1 / 2 / -1;
    padding-inline: var(--pad);
    background: #142439;
    color: #ccdaed;
    --soft: #263d57;
    --accent: #75efd2;
    --muted: #bdd0e8;
    overflow-x: auto;
    scrollbar-width: thin;
  }
  .lower {
    margin-left: auto;
  }
  button {
    padding: 6px 10px;
    min-height: var(--control);
    text-align: left;
  }
  .places button {
    border-radius: 0;
    min-height: 42px;
    flex: none;
    font-weight: 550;
    white-space: nowrap;
  }
  .places :is(.here, .section) {
    color: var(--accent);
    box-shadow: inset 0 -3px;
    background: linear-gradient(to top, #71ffdd14, transparent);
  }
  .places small {
    background: #ffffff14;
    color: inherit;
    padding: 1px 6px;
    border-radius: 5px;
  }
  .warn small {
    color: #ffcf94;
    background: #ffac521f;
  }
  .collections {
    grid-area: 2 / 1;
    width: clamp(200px, 18cqw, 255px);
    overflow-y: auto;
    padding: 12px 9px;
    background: var(--bar);
    border-right: 1px solid var(--line);
    scrollbar-width: thin;
  }
  .collections button {
    width: 100%;
  }
  .collections .here {
    background: var(--tint);
    color: var(--accent);
    box-shadow: inset 3px 0;
    font-weight: 625;
  }
  .collections span {
    flex: 1;
  }
  .collections :global(svg) {
    color: var(--muted);
  }
  .collections button:first-child :global(svg) {
    color: var(--warn);
  }
  .kicker {
    margin: 18px 10px 6px;
  }
  i {
    width: 9px;
    height: 9px;
    margin-inline: 4px;
    border-radius: 3px;
    transform: skew(-12deg);
    flex: none;
  }
  small {
    font-size: 11px;
  }
  @media (max-width: 1050px) {
    .places,
    .lower {
      gap: 3px;
    }
    button {
      padding-inline: 7px;
      gap: 6px;
    }
  }
  @media (max-width: 880px) {
    .collections {
      display: none;
    }
    .open .collections {
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(min(185px, 100%), 1fr));
      width: auto;
      max-height: 35vh;
      border-bottom: 1px solid var(--line);
    }
    .kicker {
      grid-column: 1/-1;
      margin-top: 6px;
    }
    .lower span {
      position: absolute;
      clip-path: inset(50%);
      overflow: hidden;
      width: 1px;
      height: 1px;
    }
    .places {
      padding-inline: 6px;
    }
  }
  @media (max-width: 710px) {
    .places small {
      display: none;
    }
    .places > button:nth-child(n + 3) span {
      position: absolute;
      clip-path: inset(50%);
      overflow: hidden;
      width: 1px;
      height: 1px;
    }
  }
  @media (max-width: 420px) {
    .places > button:first-child span {
      position: absolute;
      clip-path: inset(50%);
      overflow: hidden;
      width: 1px;
      height: 1px;
    }
    .places button {
      padding-inline: 5px;
    }
  }
</style>
