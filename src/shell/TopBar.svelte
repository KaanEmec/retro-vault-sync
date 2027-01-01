<script lang="ts">
  import { api } from '../lib/api'
  import { app } from '../lib/app.svelte'
  import { text } from '../lib/text'
  import Button from '../parts/Button.svelte'
  import { find } from '../screens/find/words'
  import Icon from '../parts/Icon.svelte'
  import Logo from './Logo.svelte'

  let { vaultOpen, railOpen = $bindable() }: { vaultOpen: boolean; railOpen: boolean } = $props()
  const operation = $derived(app.operation)
  /** A lookup that runs, waits or can continue. */
  const looking = $derived(app.lookup && find.header[app.lookup.state])

  /** D-114: remembered destinations with changes waiting, counted from the vault alone. */
  let waiting = $state(0)
  let counting = false
  let isStale = false
  /** One count at a time. Changes that come meanwhile are counted together afterwards. */
  async function countWaiting() {
    isStale = true
    if (counting) return
    counting = true
    while (isStale) {
      isStale = false
      // One that fails says nothing, so the last number stays.
      waiting = await api.destinationsWaiting().catch(() => waiting)
    }
    counting = false
  }
  $effect(() => {
    // After every change of the library, such as an update that finished, once it is quiet: in a
    // large vault a count takes up to a second.
    if (!vaultOpen || !app.summary) return
    const timer = setTimeout(countWaiting, 300)
    return () => clearTimeout(timer)
  })

  function openExport() {
    app.go({ name: 'export', games: app.selected.size ? [...app.selected] : undefined })
  }
</script>

<header>
  {#if vaultOpen && app.place.name === 'vault'}
    <span class="toggle">
      <Button
        kind="icon"
        icon="menu"
        label={text.shell.navigation}
        aria-expanded={railOpen}
        onclick={() => (railOpen = !railOpen)}
      />
    </span>
  {/if}
  <Logo />
  {#if app.vault && app.vault.state === 'open'}
    <span class="vault"><Icon name="drive" />{app.vault.vault.name}</span>
  {/if}
  <div class="buttons">
    {#if app.inTask}
      <Button kind="plain" icon="prev" onclick={() => app.backToVault()}>
        {app.place.name === 'operation' ? text.shell.browse : text.shell.backToVault}
      </Button>
    {:else if vaultOpen && operation}
      <Button icon="clock" onclick={() => app.go({ name: 'operation', id: operation.id })}>
        {operation.state === 'running' ? text.shell.copying : text.shell.stopped}
      </Button>
    {:else if vaultOpen}
      {#if looking}
        <Button icon="search" onclick={() => app.go({ name: 'find' })}>{looking}</Button>
      {/if}
      <Button icon="import" onclick={() => app.go({ name: 'import' })}>{text.shell.import}</Button>
      <Button kind="primary" icon="export" onclick={openExport}>
        {#if app.selected.size}
          {text.shell.exportSome(app.selected.size)}
        {:else if waiting}
          {text.shell.exportWaiting(waiting)}
        {:else}
          {text.shell.export}
        {/if}
      </Button>
    {/if}
    <Button
      kind="icon"
      icon="moon"
      label={text.shell.appearance}
      onclick={() => app.switchTheme()}
    />
  </div>
</header>

<style>
  header {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 12px;
    padding: 9px var(--pad);
    --accent: #75efd2;
    --on-accent: #092735;
    --sun: #ffa365;
    --text: #f8fbff;
    --muted: #bdd0e8;
    --line: #3e536c;
    --raised: #20344d;
    --soft: #314966;
    color: var(--text);
    background: #142439;
    border-bottom: 1px solid #ffffff14;
  }
  .toggle {
    display: none;
  }
  .vault {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    margin-left: 9px;
    padding-left: 20px;
    border-left: 1px solid var(--line);
    color: var(--muted);
  }
  .buttons {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    margin-left: auto;
  }
  @media (max-width: 880px) {
    .toggle {
      display: inline-flex;
    }
    .vault {
      display: none;
    }
  }
  @media (max-width: 675px) {
    header {
      gap: 8px;
    }
    .buttons {
      gap: 4px;
    }
  }
</style>
