<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import type { Vault, VaultState } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Row from '../../parts/Row.svelte'
  import Version from '../../parts/Version.svelte'
  import Recovery from './Recovery.svelte'
  import { situation } from './situation'

  /** The first opening, a vault that doesn't open, or the choice of another vault. */
  let { state: vault }: { state: VaultState } = $props()

  const words = $derived(situation(vault))
  const failed = $derived(vault.state !== 'none' && vault.state !== 'open')
  const shownPath = $derived(
    vault.state === 'open' ? vault.vault.path : 'path' in vault && vault.path,
  )
  let recent = $state.raw<Vault[]>([])
  const others = $derived(recent.filter((other) => other.path !== shownPath))
  let busy = $state(false)

  $effect(() => {
    void vault
    api.recentVaults().then((vaults) => (recent = vaults), app.fail.bind(app))
  })

  /** Runs what ends in a new state. `null` means that the person cancelled. */
  async function run(work: () => Promise<VaultState | null>) {
    busy = true
    try {
      const next = await work()
      if (next) await app.setVault(next)
    } catch (error) {
      app.fail(error)
    } finally {
      busy = false
    }
  }

  async function pick(title: string, then: (path: string) => Promise<VaultState>) {
    const path = await api.pickFolder(title)
    return path === null ? null : then(path)
  }
</script>

<div class="stage welcome">
  <div>
    <div class="intro" role={failed ? 'alert' : undefined}>
      <div class="line">
        <span class="symbol"><Icon name={words.icon} size={21} /></span>
        <h2>{words.title}</h2>
      </div>
      <p>{words.text}</p>
      {#if failed}<small>{text.start.lastSeen}: <span class="mono">{shownPath}</span></small>{/if}
    </div>
    {#if vault.state === 'none' || vault.state === 'open'}
      <Row
        icon="import"
        title={text.start.import}
        text={text.start.importText}
        disabled={busy}
        onclick={() => app.go({ name: 'import' })}
      />
    {:else}
      <Recovery {vault} {busy} {run} {pick} />
    {/if}
    <Row
      icon="folder"
      title={failed ? text.start.openOther : text.start.open}
      text={text.start.openText}
      disabled={busy}
      onclick={() => run(() => pick(text.start.open, api.openVault))}
    />
    {#if !failed}
      <Button
        kind="link"
        icon="plus"
        disabled={busy}
        onclick={() => run(() => pick(text.start.createIn, api.createVault))}
      >
        {text.start.create}
      </Button>
    {/if}
    {#if others.length}
      <section class="part">
        <h3 class="kicker">{text.start.recent}</h3>
        {#each others as { path, name } (path)}
          <Row
            icon="drive"
            title={name}
            text={path}
            disabled={busy}
            onclick={() => run(() => api.openVault(path))}
          />
        {/each}
      </section>
    {/if}
    <div class="version"><Version /></div>
  </div>
</div>

<style>
  .intro {
    margin-bottom: 16px;
  }
  h2 {
    flex: 1;
  }
  .welcome :global(.link) {
    margin-top: 8px;
  }
  p {
    margin-block: 12px;
    font-size: 14px;
  }
  .version {
    margin-top: 12px;
  }
  .symbol {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: var(--radius);
    color: var(--accent);
    background: var(--tint);
  }
</style>
