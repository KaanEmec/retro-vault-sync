<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { arrive } from '../../lib/focus'
  import { dateTime } from '../../lib/format'
  import type { LookupStatus } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Info from '../../parts/Info.svelte'
  import Notice from '../../parts/Notice.svelte'
  import Progress from '../../parts/Progress.svelte'
  import { find, scopeText } from './words'

  /** How far the lookup is, each site's queue, and Stop or Continue. */
  let { status, onresults }: { status: LookupStatus; onresults: () => void } = $props()

  const THUMBNAILS = 'libretro thumbnails'
  const name = (id: string) => (id === 'databases' ? find.databasesName : THUMBNAILS)
  const asked = $derived(status.sites.reduce((sum, site) => sum + site.asked, 0))
  const total = $derived(status.sites.reduce((sum, site) => sum + site.total, 0))
  const percent = $derived(total ? Math.floor((asked / total) * 100) : 0)
  const paused = $derived(status.state === 'stopped' || status.state === 'closed')
  const waiting = $derived(status.sites.find((site) => site.waitsUntil))
  const heading = $derived(
    status.state === 'closed'
      ? find.closed
      : status.state === 'stopped'
        ? find.stopped
        : status.state === 'waiting' && waiting
          ? find.waitingFor(name(waiting.id))
          : find.looking(status.games),
  )
  const online = $derived(status.sites.find((site) => site.id !== 'databases'))

  async function run(work: () => Promise<unknown>) {
    try {
      await work()
    } catch (error) {
      app.fail(error)
    }
  }
</script>

<div class="stage welcome">
  <div class={['symbol', { paused: paused || waiting }]}>
    <Icon name={paused || waiting ? 'clock' : 'search'} size={26} />
  </div>
  <p class="kicker">{scopeText(status.scope, status.games)}</p>
  <h2 {@attach arrive}>{heading}</h2>
  <p>{find.queues}</p>
  <Progress label={find.progress} value={asked} {total} />
  <div class="between">
    <b aria-live="polite">{percent}%</b>
    <small>{find.soFar(status)}</small>
  </div>
  <div class="sites">
    {#each status.sites as site (site.id)}
      <Info name={name(site.id)} value={find.asked(site.asked, site.total)} />
    {/each}
  </div>
  {#if waiting?.waitsUntil}
    <Notice
      icon="clock"
      tone="warn"
      title={find.waitTitle(name(waiting.id))}
      text={find.waitText(dateTime(waiting.waitsUntil))}
    />
  {/if}
  {#if status.recognising}
    <Notice icon="clock" title={find.recognisingTitle} text={find.recognisingText} />
  {/if}
  {#if online}<small>{find.noDailyLimit}</small>{/if}
  {#if status.error}
    <Notice icon="warn" tone="bad" title={find.errorTitle} text={status.error} />
  {/if}
  {#if status.state === 'closed'}
    <Notice
      icon="shield"
      title={find.closedTitle}
      text={find.closedText(online?.asked ?? asked, status.games)}
    />
  {:else if status.state === 'stopped'}
    <Notice icon="shield" title={find.stoppedTitle} text={find.stoppedText} />
  {/if}
  <div class="actions">
    <Button kind="link" onclick={onresults}>{find.seeResults}</Button>
    {#if paused}
      <Button
        kind="primary"
        icon="play"
        onclick={() => run(async () => (app.lookup = await api.continueLookup()))}
      >
        {find.continue}
      </Button>
    {:else}
      <Button icon="pause" onclick={() => run(() => api.stopLookup())}>{find.stop}</Button>
    {/if}
  </div>
</div>

<style>
  .symbol {
    display: grid;
    place-items: center;
    width: 52px;
    height: 52px;
    margin-bottom: 14px;
    border-radius: 14px;
    color: var(--accent);
    background: var(--tint);
  }
  .symbol.paused {
    color: var(--warn);
  }
  .sites {
    margin-top: 14px;
  }
</style>
