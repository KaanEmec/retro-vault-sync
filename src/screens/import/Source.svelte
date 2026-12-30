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
  <p class="note"><Icon name="import" />{text.import.drop}</p>
  {#if wizard.mediaPath}
    <p class="note">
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
    <div>
      <Button
        kind="link"
        icon="image"
        onclick={() => pickMedia().catch((error) => app.fail(error))}
      >
        {text.import.addMediaFolder}
      </Button>
    </div>
  {/if}
  {#if !wizard.databaseLater}
    <GameDatabase
      offer
      onlater={() => (wizard.databaseLater = true)}
      oninstalled={() => wizard.databaseInstalled()}
    />
  {/if}
</section>
<Dock>
  {#if wizard.plan}
    <Button kind="primary" onclick={() => wizard.go('what')}>{text.import.next}</Button>
  {/if}
</Dock>

<style>
  .lines :global(button) {
    min-height: 54px;
    border-bottom: 0;
    padding-inline: 14px;
  }
</style>
