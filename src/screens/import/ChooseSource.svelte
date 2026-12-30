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
  import Notice from '../../parts/Notice.svelte'
  import Row from '../../parts/Row.svelte'

  interface Props {
    path: string | null
    /** Last part of `path`. */
    name: string
    mediaPath: string | null
    onscan: () => void
  }
  let { path = $bindable(), name, mediaPath = $bindable(), onscan }: Props = $props()

  let cards = $state.raw<Drive[]>([])
  let picked = $state<'folder' | 'file'>('folder')
  const fromCard = $derived(cards.some((card) => card.path === path))

  onMount(async () => {
    try {
      cards = (await api.drives()).filter((drive) => drive.kind === 'card' && drive.online)
    } catch (error) {
      app.fail(error)
    }
  })

  async function pick(kind: 'folder' | 'file') {
    const chosen =
      kind === 'folder'
        ? await api.pickFolder(text.import.where)
        : await api.pickFile(text.import.where, [])
    if (!chosen) return
    picked = kind
    path = chosen
  }
  async function pickMedia() {
    mediaPath = (await api.pickFolder(text.import.mediaFolder)) ?? mediaPath
  }
</script>

{#snippet own(kind: 'folder' | 'file')}
  {const chosen = $derived(path !== null && !fromCard && picked === kind)}
  <Row
    icon={kind}
    title={text.import[kind]}
    text={chosen ? path! : text.import[`${kind}Text`]}
    {chosen}
    onclick={() => pick(kind).catch((error) => app.fail(error))}
  >
    {#snippet end()}<Icon name={chosen ? 'verified' : 'next'} />{/snippet}
  </Row>
{/snippet}

<div class="stage">
  <div class="heading">
    <div>
      <h2 {@attach arrive}>{text.import.where}</h2>
      <p>{text.import.whereText}</p>
    </div>
  </div>
  <div class="split">
    <div>
      <div class="kicker">{text.import.choose}</div>
      {#each cards as card (card.path)}
        <Row
          icon="sd"
          title={card.name}
          text={card.path}
          chosen={card.path === path}
          onclick={() => (path = card.path)}
        >
          {#snippet end()}<Icon name={card.path === path ? 'verified' : 'next'} />{/snippet}
        </Row>
      {/each}
      {@render own('folder')}
      {@render own('file')}
      {#if !app.summary?.games}
        <div class="database"><GameDatabase first /></div>
      {/if}
    </div>
    <aside class="well">
      <div class="kicker">{text.import.readOnly}</div>
      <h3>{path ? name : text.import.nothingChosen}</h3>
      <p>{path ?? text.import.nothingChosenText}</p>
      <Notice
        icon="shield"
        tone="good"
        title={text.import.untouched}
        text={text.import.untouchedText}
      />
      {#if mediaPath}
        <div class="between">
          <span>
            <small>{text.import.mediaFolder}</small><br />
            {mediaPath}
          </span>
          <Button
            kind="icon"
            icon="close"
            label={text.import.removeMediaFolder}
            onclick={() => (mediaPath = null)}
          />
        </div>
      {:else}
        <Button
          kind="link"
          icon="image"
          onclick={() => pickMedia().catch((error) => app.fail(error))}
        >
          {text.import.addMediaFolder}
        </Button>
      {/if}
      <div class="actions">
        <Button kind="primary" icon="scan" disabled={!path} onclick={onscan}>
          {text.import.scan}
        </Button>
      </div>
    </aside>
  </div>
</div>

<style>
  .database {
    margin-top: 18px;
  }
  .between {
    flex-wrap: nowrap;
  }
</style>
