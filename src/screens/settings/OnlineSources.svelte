<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import type { OnlineSource } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Consent from '../find/Consent.svelte'
  import { find } from '../find/words'

  /** The sites that Find artwork and details may ask. After "Not now", only this asks again. */
  let sites = $state.raw<OnlineSource[]>([])
  let reading = $state.raw<OnlineSource | null>(null)
  let said = $state('')

  const load = () =>
    api.onlineSources().then(
      (answer) => (sites = answer),
      (error) => app.fail(error),
    )
  $effect(() => void load())

  async function answer(site: OnlineSource, allow: boolean) {
    try {
      await api.answerOnlineSource(site.id, allow)
      said = `${site.name}: ${allow ? find.allowed : find.notAllowed}`
      await load()
    } catch (error) {
      app.fail(error)
    }
  }
</script>

<section class="part">
  <h3 id="sources" tabindex="-1">{find.onlineSources}</h3>
  <p class="muted">{find.onlineSourcesText}</p>
  {#each sites as site (site.id)}
    <div class="site">
      <div class="between">
        <b>{site.name}</b>
        <small>
          {site.allowed ? find.allowed : site.allowed === false ? find.notAllowed : find.asksBefore}
        </small>
      </div>
      <small class="muted">{find.licenceOf(site.licence)}</small>
      <div class="line">
        <Button
          kind="link"
          aria-label={find.whatIsSentLabel(site.name)}
          onclick={() => (reading = site)}
        >
          {find.whatIsSent}
        </Button>
        {#if site.allowed}
          <Button
            kind="link"
            aria-label={find.stopAllowingLabel(site.name)}
            onclick={() => answer(site, false)}
          >
            {find.stopAllowing}
          </Button>
        {:else}
          <Button
            kind="link"
            aria-label={find.allowLabel(site.name)}
            onclick={() => answer(site, true)}
          >
            {find.allow}
          </Button>
        {/if}
      </div>
    </div>
  {/each}
  <p class="sr-only" role="status">{said}</p>
</section>

{#if reading}
  <Consent site={reading} onclose={() => (reading = null)} />
{/if}

<style>
  .site {
    display: grid;
    gap: 3px;
    padding-block: 10px;
    border-bottom: 1px solid var(--line);
  }
</style>
