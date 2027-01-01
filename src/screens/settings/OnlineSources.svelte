<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import type { OnlineSource } from '../../lib/types'
  import Badge from './Badge.svelte'
  import Button from '../../parts/Button.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Consent from '../find/Consent.svelte'
  import { find } from '../find/words'
  import Line from './Line.svelte'

  /** Settings › Online sources: the sites that Find artwork and details may ask. After "Not now",
   *  only this asks again. Opening it asks no site. */
  let sites = $state.raw<OnlineSource[]>([])
  /** The site whose consent is open: only to read it, or to allow the site. */
  let open = $state.raw<{ site: OnlineSource; asks: boolean } | null>(null)
  let said = $state('')

  const load = () =>
    api.onlineSources().then(
      (answer) => (sites = answer),
      (error) => app.fail(error),
    )
  $effect(() => void load())

  async function answer(site: OnlineSource, allow: boolean) {
    open = null
    try {
      await api.answerOnlineSource(site.id, allow)
      said = `${site.name}: ${allow ? find.allowed : find.notAllowed}`
      await load()
    } catch (error) {
      app.fail(error)
    }
  }
</script>

<div class="heading">
  <div>
    <h3 tabindex="-1">{find.onlineSources}</h3>
    <p>{find.onlineSourcesText}</p>
  </div>
</div>
{#each sites as site (site.id)}
  <section aria-label={site.name}>
    <Line icon="network" tone="blue" title={site.name} text={find.thumbnailsGive}>
      {#snippet action()}
        {#if site.allowed}
          <Badge icon="verified">{find.allowed}</Badge>
        {:else}
          <Badge plain>{site.allowed === false ? find.notAllowed : find.askFirst}</Badge>
        {/if}
      {/snippet}
    </Line>
    <div class="between">
      <Button
        kind="link"
        icon="shield"
        aria-label={find.whatIsSentLabel(site.name)}
        onclick={() => (open = { site, asks: false })}
      >
        {find.whatIsSent}
      </Button>
      {#if site.allowed}
        <Button
          icon="dash"
          aria-label={find.stopAllowingLabel(site.name)}
          onclick={() => answer(site, false)}
        >
          {find.stopAllowing}
        </Button>
      {:else}
        <Button
          kind="primary"
          icon="check"
          aria-label={find.allowLabel(site.name)}
          onclick={() => (open = { site, asks: true })}
        >
          {find.allowOpen}
        </Button>
      {/if}
    </div>
  </section>
{/each}
<p class="hint"><Icon name="shield" size={17} />{find.onlyOnLookup}</p>
<p class="sr-only" role="status">{said}</p>

{#if open}
  {const { site, asks } = $derived(open)}
  <!-- Not now leaves the answer as it was. -->
  <Consent
    {site}
    onanswer={asks ? (allow) => (allow ? answer(site, true) : (open = null)) : undefined}
    onclose={() => (open = null)}
  />
{/if}

<style>
  .between {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 14px;
  }
</style>
