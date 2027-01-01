<script lang="ts">
  import { onMount, tick } from 'svelte'
  import { api } from '../../lib/api'
  import { app, type Place, type SettingsPage } from '../../lib/app.svelte'
  import type { IconName } from '../../lib/icons'
  import { text } from '../../lib/text'
  import type { VaultStorage } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Select from '../../parts/Select.svelte'
  import Stamp from '../../parts/Stamp.svelte'
  import { find } from '../find/words'
  import About from './About.svelte'
  import Appearance from './Appearance.svelte'
  import Databases from './Databases.svelte'
  import Maintenance from './Maintenance.svelte'
  import OnlineSources from './OnlineSources.svelte'
  import VaultPage from './VaultPage.svelte'

  /** Settings: six pages, one at a time. */
  let { place }: { place: Extract<Place, { name: 'settings' }> } = $props()

  const words = text.settings
  const groups: { name: string; pages: [SettingsPage, string, IconName][] }[] = [
    {
      name: words.groups.library,
      pages: [
        ['vault', words.vault, 'drive'],
        ['databases', text.gameDatabase.titles, 'stack'],
        ['sources', find.onlineSources, 'network'],
      ],
    },
    {
      name: words.groups.application,
      pages: [
        ['appearance', words.appearance, 'moon'],
        ['maintenance', words.maintenance, 'settings'],
        ['about', words.about, 'doc'],
      ],
    },
  ]
  const page = $derived(place.page ?? 'vault')

  // Settings is only reachable with an open vault.
  const vault = $derived(app.vault?.state === 'open' ? app.vault.vault : null)
  let storage = $state.raw<VaultStorage | null | undefined>(null)
  $effect(() => {
    // The summary changes with the library and with the vault.
    void app.summary
    api.vaultStorage().then(
      (answer) => (storage = answer),
      (error) => {
        storage = undefined
        app.fail(error)
      },
    )
  })

  let body: HTMLElement | undefined = $state()
  /** The heading of the page gets the focus, so that it is read and Tab goes on from there. */
  async function arrive() {
    await tick()
    if (body) body.scrollTop = 0
    body?.querySelector<HTMLElement>('h3')?.focus()
  }
  // A link that leads to one page, such as from Find artwork.
  onMount(() => void (place.page && arrive()))

  /** The way back stays with the place, also from another page. */
  function choose(page: SettingsPage) {
    app.place = { ...place, page }
  }
</script>

{#if vault}
  <div class="settings">
    <div class="index">
      <h2>{words.title}</h2>
      <nav aria-label={words.pages}>
        {#each groups as group (group.name)}
          <p class="kicker">{group.name}</p>
          {#each group.pages as [id, label, icon] (id)}
            <button
              type="button"
              aria-current={page === id ? 'page' : undefined}
              onclick={() => {
                choose(id)
                void arrive()
              }}
            >
              <Icon name={icon} size={17} />{label}
            </button>
          {/each}
        {/each}
      </nav>
      <div class="picker">
        <!-- The focus stays here, since the arrow keys may go through several pages. -->
        <Select
          label={words.page}
          value={page}
          options={groups.flatMap((group) =>
            group.pages.map(([value, label]) => ({ value, label, group: group.name })),
          )}
          onchoose={choose}
        />
      </div>
      <div class="vault">
        <Stamp icon="drive" />
        <div>
          <b>{vault.name}</b>
          {#if storage}<small>{words.available(storage.freeBytes)}</small>{/if}
        </div>
      </div>
    </div>
    <div class="body" bind:this={body}>
      <div class="sheet">
        {#if place.back}
          <div class="back">
            <Button kind="link" icon="prev" onclick={() => app.back()}>{words.backToTask}</Button>
          </div>
        {/if}
        {#if page === 'vault'}
          <VaultPage {vault} {storage} />
        {:else if page === 'sources'}
          <OnlineSources />
        {:else if page === 'appearance'}
          <Appearance />
        {:else if page === 'about'}
          <About />
        {/if}
        <Databases shown={page === 'databases'} />
        <Maintenance shown={page === 'maintenance'} />
      </div>
    </div>
  </div>
{/if}

<style>
  .settings {
    display: grid;
    grid-template-columns: clamp(210px, 19.8vw, 262px) minmax(0, 1fr);
    flex: 1;
    min-height: 0;
  }
  .index {
    display: flex;
    flex-direction: column;
    padding: 23px 12px 14px;
    overflow: auto;
    background: var(--bar);
    border-right: 1px solid var(--line);
  }
  h2 {
    margin: 0 10px 12px;
  }
  nav {
    display: grid;
    gap: 3px;
  }
  .kicker {
    margin: 9px 12px 4px;
  }
  button + .kicker {
    margin-top: 23px;
  }
  nav button {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 40px;
    padding: 8px 12px;
    text-align: left;
  }
  nav button > :global(svg) {
    color: var(--muted);
  }
  nav button[aria-current] {
    color: var(--accent);
    background: var(--tint);
    box-shadow: inset 3px 0;
    font-weight: 630;
  }
  nav button[aria-current] > :global(svg) {
    color: inherit;
  }
  .picker {
    display: none;
  }
  .vault {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: auto 7px 0;
    padding-top: 14px;
    border-top: 1px solid var(--line);
  }
  .vault small {
    display: block;
  }
  .body {
    position: relative;
    min-height: 0;
    overflow: auto;
    scrollbar-gutter: stable;
  }
  .sheet {
    width: min(100%, 920px);
    margin: auto;
    padding: clamp(24px, 4.5vh, 48px) clamp(20px, 3vw, 42px) 34px;
  }
  .back {
    margin-bottom: 8px;
  }
  /* What the pages share. */
  .sheet :global {
    .heading {
      margin-bottom: 24px;
      flex-wrap: wrap;
    }
    h3 {
      font-size: 24px;
      font-weight: 650;
      letter-spacing: -0.035em;
      line-height: 1.25;
    }
    h4 {
      margin: 0;
      font-size: 16px;
      font-weight: 640;
      letter-spacing: -0.018em;
    }
    section {
      margin-top: 27px;
    }
    section > h4 {
      margin-bottom: 10px;
    }
    .hint {
      display: flex;
      align-items: flex-start;
      gap: 8px;
      margin-top: 14px;
      font-size: 12.5px;
      line-height: 1.5;
      color: var(--muted);
    }
    .hint svg {
      margin-top: 1px;
      color: var(--accent);
    }
  }
  @media (max-width: 1050px) {
    .settings {
      grid-template-columns: 202px minmax(0, 1fr);
    }
  }
  @media (max-width: 900px) {
    .settings {
      display: flex;
      flex-direction: column;
    }
    .index {
      flex: none;
      flex-direction: row;
      align-items: center;
      flex-wrap: wrap;
      gap: 8px 14px;
      padding: 8px clamp(14px, 3vw, 42px);
      border-right: none;
      border-bottom: 1px solid var(--line);
    }
    h2 {
      margin: 0;
      font-size: 17px;
    }
    nav {
      display: none;
    }
    .picker {
      display: block;
      flex: 1 1 180px;
      max-width: 320px;
    }
    .vault {
      margin: 0 0 0 auto;
      padding: 0;
      border: none;
    }
    .body {
      flex: 1;
    }
  }
  @media (max-width: 640px) {
    .vault {
      display: none;
    }
    .sheet {
      padding: 18px 14px 24px;
    }
    .sheet :global(.heading) {
      margin-bottom: 15px;
    }
    .sheet :global(h3) {
      font-size: 21px;
    }
  }
  @media (max-height: 490px) {
    .sheet {
      padding-top: 14px;
    }
    .sheet :global(.heading) {
      margin-bottom: 12px;
    }
  }
</style>
