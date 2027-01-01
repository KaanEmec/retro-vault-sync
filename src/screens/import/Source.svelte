<script lang="ts">
  import { onMount } from 'svelte'
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { arrive } from '../../lib/focus'
  import { text } from '../../lib/text'
  import type { Drive } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import GameDatabase from '../../parts/GameDatabase.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Row from '../../parts/Row.svelte'
  import Dock from './Dock.svelte'
  import { limitName } from './limit'
  import { wizard } from './wizard.svelte'

  /** 1. Where are your games? A click starts reading. */
  let cards = $state.raw<Drive[]>([])
  /** Skyscraper's cache: media and details for games of the vault. */
  let cache = $state<string | null>(null)
  const fromList = $derived(
    cards.some((card) => card.path === wizard.path) || (cache !== null && cache === wizard.path),
  )

  onMount(async () => {
    try {
      const [drives, found] = await Promise.all([api.drives(), api.skyscraperCache()])
      cards = drives.filter((drive) => drive.kind === 'card' && drive.online)
      cache = found
    } catch (error) {
      app.fail(error)
    }
  })

  async function pick(kind: 'folder' | 'file') {
    const chosen =
      kind === 'folder'
        ? await api.pickFolder(text.import.where)
        : await api.pickFile(text.import.where, [])
    if (chosen) wizard.choose(chosen)
  }
  async function pickMedia() {
    const path = await api.pickFolder(text.import.mediaFolder)
    if (path) wizard.setMediaPath(path)
  }
</script>

{#snippet own(kind: 'folder' | 'file')}
  {const chosen = $derived(
    wizard.path !== null && !fromList && /\.\w{1,4}$/.test(wizard.path) === (kind === 'file'),
  )}
  <Row
    icon={kind}
    title={text.import[kind]}
    text={chosen ? wizard.path! : text.import[`${kind}Text`]}
    {chosen}
    onclick={() => pick(kind).catch((error) => app.fail(error))}
  />
{/snippet}

<section class="body">
  <div>
    <h2 {@attach arrive}>
      {wizard.limit ? text.import.whereFor(limitName(wizard.limit)) : text.import.where}
    </h2>
    <p class="lead">{text.import.whereText}</p>
  </div>
  <div class="sources">
    <div>
      <div class="lines" role="group" aria-label={text.import.sources}>
        {#each cards as card (card.path)}
          <Row
            icon="sd"
            title={card.name}
            text={card.path}
            chosen={card.path === wizard.path}
            onclick={() => wizard.choose(card.path)}
          />
        {/each}
        {#if cache}
          <Row
            icon="stack"
            title={text.import.skyscraper}
            text={text.import.skyscraperText}
            chosen={cache === wizard.path}
            onclick={() => wizard.choose(cache!)}
          />
        {/if}
        {@render own('folder')}
        {@render own('file')}
      </div>
      <p class="note drop"><Icon name="import" size={19} />{text.import.drop}</p>
    </div>
    <div class="extras">
      {#if wizard.mediaPath}
        <p class="note media">
          <Icon name="image" />
          <span>{text.import.mediaFolder}: {wizard.mediaPath}</span>
          <Button
            kind="icon"
            icon="close"
            label={text.import.removeMediaFolder}
            onclick={() => wizard.setMediaPath(null)}
          />
        </p>
      {:else}
        <Button icon="image" onclick={() => pickMedia().catch((error) => app.fail(error))}>
          {text.import.addMediaFolder}
        </Button>
      {/if}
      {#if !wizard.databaseLater}
        <GameDatabase
          onlater={() => (wizard.databaseLater = true)}
          oninstalled={() => wizard.databaseInstalled()}
        />
      {/if}
    </div>
  </div>
</section>
{#if wizard.plan}
  <Dock>
    <Button kind="primary" onclick={() => wizard.go('what')}>{text.import.next}</Button>
  </Dock>
{/if}

<style>
  .sources {
    display: grid;
    grid-template-columns: minmax(0, 1.4fr) minmax(280px, 1fr);
    align-items: start;
    gap: var(--panel);
  }
  .drop {
    justify-content: center;
    padding: 16px;
    margin-top: 12px;
    border: 1px dashed var(--field);
    border-radius: var(--radius);
  }
  .extras {
    display: grid;
    gap: 14px;
  }
  .extras :global(.offer) {
    background: var(--bar);
    border-radius: var(--radius);
  }
  .media {
    padding: 6px 10px;
    background: var(--tint);
    border-radius: var(--radius);
  }
  .media span {
    flex: 1;
  }
  .lines :global(button) {
    min-height: 60px;
    border-bottom: 0;
    padding-inline: 14px;
  }
  .lines :global(button > svg:first-child) {
    color: var(--accent);
  }
  @media (max-width: 695px) {
    .sources {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
