<script lang="ts">
  import { onMount } from 'svelte'
  import { app } from './lib/app.svelte'
  import { holdFocus } from './lib/focus'
  import { isFree } from './lib/keys'
  import { text } from './lib/text'
  import Notice from './parts/Notice.svelte'
  import Button from './parts/Button.svelte'
  import Activity from './screens/activity/Activity.svelte'
  import Attention from './screens/attention/Attention.svelte'
  import CloseQuestion from './screens/operation/CloseQuestion.svelte'
  import Export from './screens/export/Export.svelte'
  import Find from './screens/find/Find.svelte'
  import GameLists from './screens/lists/GameLists.svelte'
  import Import from './screens/import/Import.svelte'
  import OperationView from './screens/operation/OperationView.svelte'
  import Settings from './screens/settings/Settings.svelte'
  import Start from './screens/start/Start.svelte'
  import SystemFiles from './screens/system-files/SystemFiles.svelte'
  import Vault from './screens/vault/Vault.svelte'
  import ProgressStrip from './shell/ProgressStrip.svelte'
  import Rail from './shell/Rail.svelte'
  import StatusBar from './shell/StatusBar.svelte'
  import TopBar from './shell/TopBar.svelte'

  let railOpen = $state(false)
  const vaultOpen = $derived(app.vault?.state === 'open')
  const place = $derived(app.place)

  onMount(() => {
    void app.start()
    return () => app.stop()
  })
  $effect(() => {
    void place
    railOpen = false
  })

  function onkeydown(event: KeyboardEvent) {
    if (!isFree(event)) return
    const search = document.querySelector<HTMLInputElement>('main input[type=search]')
    if (event.key === '/' && search) {
      event.preventDefault()
      search.focus()
      search.select()
    } else if (event.key === 'Escape' && railOpen) {
      event.preventDefault()
      railOpen = false
    }
  }
</script>

<svelte:window {onkeydown} />
<CloseQuestion />

<TopBar {vaultOpen} bind:railOpen />
{#if app.operation && place.name !== 'operation'}<ProgressStrip operation={app.operation} />{/if}
{#if app.error}
  <div class="error">
    <Notice icon="missing" tone="bad" role="alert" title={app.error.title} text={app.error.text}>
      {#snippet action()}
        {#if app.error?.retry}
          <Button kind="link" onclick={() => app.retry()}>{text.common.retry}</Button>
        {/if}
        <Button
          kind="icon"
          icon="close"
          label={text.common.close}
          onclick={() => (app.error = null)}
        />
      {/snippet}
    </Notice>
  </div>
{/if}

<div class="body">
  {#if vaultOpen && !app.inTask && app.summary}
    <Rail summary={app.summary} open={railOpen} />
  {/if}
  <main {@attach holdFocus}>
    {#if !app.vault}
      <p class="loading" role="status">{text.common.loading}</p>
    {:else if place.name === 'import'}
      <Import {place} />
    {:else if app.vault.state !== 'open' || place.name === 'start'}
      <Start state={app.vault} />
    {:else if place.name === 'vault'}
      <Vault {place} />
    {:else if place.name === 'system-files'}
      <SystemFiles {place} />
    {:else if place.name === 'attention'}
      <Attention {place} />
    {:else if place.name === 'export'}
      <Export {place} />
    {:else if place.name === 'operation'}
      <OperationView {place} />
    {:else if place.name === 'lists'}
      <GameLists {place} />
    {:else if place.name === 'find'}
      <Find {place} />
    {:else if place.name === 'activity'}
      <Activity />
    {:else}
      <Settings {place} />
    {/if}
  </main>
</div>
{#if vaultOpen && app.vault?.state === 'open' && app.summary}
  <StatusBar vault={app.vault.vault} summary={app.summary} showKeys={place.name === 'vault'} />
{/if}

<style>
  .body {
    flex: 1 1 0;
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    grid-template-rows: auto minmax(0, 1fr);
    min-height: 0;
  }
  main {
    grid-area: 2 / 2;
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow: auto;
  }
  .loading {
    margin: auto;
    font-size: 14px;
  }
  .error {
    padding-inline: var(--panel);
  }
  @media (max-height: 340px) {
    .body {
      flex: 1 0 auto;
    }
  }
  @media (max-width: 880px) {
    .body {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: auto auto minmax(0, 1fr);
    }
    main {
      grid-area: 3 / 1;
    }
  }
</style>
