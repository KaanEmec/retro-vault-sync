<script lang="ts">
  import { api } from '../../lib/api'
  import { app, type SettingsPage } from '../../lib/app.svelte'
  import { arrive } from '../../lib/focus'
  import type { FindKind, LookupSetup, MediaType, OnlineSource } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Notice from '../../parts/Notice.svelte'
  import Tick from '../../parts/Tick.svelte'
  import Consent from './Consent.svelte'
  import { find, kindName, scopeText } from './words'

  /** What should be looked up: the games with what each lacks, the kinds, and where. */
  interface Props {
    games: number[]
    scope: string
    /** Those that were ticked before, on the way back from Settings. */
    before?: FindKind[]
    onsettings: (page: SettingsPage, kinds: FindKind[]) => void
    onstarted: () => void
  }
  let { games, scope, before, onsettings, onstarted }: Props = $props()

  const SHOWN = 6
  let setup = $state.raw<LookupSetup | null>(null)
  let kinds = $state<FindKind[]>([])
  let useSite = $state(true)
  let starting = $state(false)
  /** The site whose question is open, before the first lookup with it. */
  let asking = $state.raw<OnlineSource | null>(null)
  /** Only "What is sent", without a question. */
  let reading = $state.raw<OnlineSource | null>(null)

  const site = $derived(setup?.sites[0] ?? null)
  /** A lookup that didn't ask every game yet, whose queue the new one takes. */
  const unfinished = $derived(
    !!app.lookup && ['running', 'waiting', 'stopped', 'closed'].includes(app.lookup.state),
  )
  const siteOff = $derived(site?.allowed === false)
  const mediaKinds = $derived(kinds.filter((kind) => kind !== 'details') as MediaType[])
  const usable = $derived(
    (kinds.includes('details') && !!setup?.databases) ||
      (mediaKinds.length > 0 && useSite && !siteOff),
  )

  // A cover is looked for even where each game has one, since a different one found by checksum
  // comes beside it (D-111).
  $effect(() => {
    const filter = scope.startsWith('filter:') ? (scope.slice(7) as FindKind) : null
    api.lookupSetup(games).then(
      (answer) => {
        setup = answer
        kinds = before
          ? before
          : filter
            ? [filter]
            : answer.missing.filter(([kind, n]) => n > 0 || kind === 'cover').map(([kind]) => kind)
      },
      (error) => app.fail(error),
    )
  })

  function tick(kind: FindKind, on: boolean) {
    kinds = on ? [...kinds, kind] : kinds.filter((one) => one !== kind)
  }

  /** A site that wasn't answered yet is asked first. "Not now" leaves it out, and the
   *  databases still fill in details if they were chosen. */
  async function start() {
    if (site && useSite && mediaKinds.length && site.allowed === null) {
      asking = site
      return
    }
    await begin(useSite && site?.allowed === true)
  }

  async function answer(allow: boolean) {
    const one = asking
    asking = null
    if (!one) return
    try {
      await api.answerOnlineSource(one.id, allow)
      if (allow || (kinds.includes('details') && setup?.databases)) await begin(allow)
      else setup = setup && { ...setup, sites: [{ ...one, allowed: false }] }
    } catch (error) {
      app.fail(error)
    }
  }

  async function begin(withSite: boolean) {
    starting = true
    try {
      app.lookup = await api.startLookup({
        games,
        kinds: withSite ? mediaKinds : [],
        details: kinds.includes('details'),
        scope,
      })
      onstarted()
    } catch (error) {
      app.fail(error)
    } finally {
      starting = false
    }
  }
</script>

{#snippet flag(icon: 'check' | 'dash' | 'warn', words: string, tone = '')}
  <span class={['flag', tone]}><Icon name={icon} size={14} />{words}</span>
{/snippet}

<div class="stage">
  <div class="heading">
    <div>
      <h2 {@attach arrive}>{find.what}</h2>
      <p>{scopeText(scope, games.length)}</p>
    </div>
  </div>
  {#if setup}
    <div class="split">
      <div>
        <section class="part">
          <h3 class="kicker">{find.games(setup.games.length)}</h3>
          <ul class="games">
            {#each setup.games.slice(0, SHOWN) as game (game.id)}
              <li class="between">
                <span>{game.title} <small class="muted">{app.systemName(game.system)}</small></span>
                <small>
                  {find.missing(game.lacks.map((kind) => kindName(kind).toLowerCase()))}
                </small>
              </li>
            {/each}
          </ul>
          {#if setup.games.length > SHOWN}
            <small>{find.more(setup.games.length - SHOWN)}</small>
          {/if}
        </section>
        <section class="part">
          <h3 class="kicker">{find.lookFor}</h3>
          {#each setup.missing as [kind, missing] (kind)}
            <div class="between kind">
              <Tick
                label={kindName(kind)}
                checked={kinds.includes(kind)}
                ontick={(on) => tick(kind, on)}
              />
              <small>{find.ofMissing(missing, setup.games.length)}</small>
            </div>
          {/each}
          <small>{find.lookForText}</small>
        </section>
      </div>
      <aside class="well">
        <h3 class="kicker">{find.sites}</h3>
        {#if site}
          <div class="site">
            <div class="between">
              <Tick
                label={site.name}
                checked={useSite && !siteOff}
                disabled={siteOff}
                ontick={(on) => (useSite = on)}
              />
              {#if site.allowed}
                {@render flag('check', find.allowed, 'good')}
              {:else if siteOff}
                {@render flag('dash', find.notAllowed)}
              {:else}
                {@render flag('dash', find.asksFirst)}
              {/if}
            </div>
            <small>{find.thumbnailsGive}</small>
            {#if siteOff}<small>{find.notAllowedText}</small>{/if}
            <span class="line">
              <Button
                kind="link"
                aria-label={find.whatIsSentLabel(site.name)}
                onclick={() => (reading = site)}
              >
                {find.whatIsSent}
              </Button>
              {#if siteOff}
                <Button kind="link" onclick={() => onsettings('sources', kinds)}>
                  {find.openSettings}
                </Button>
              {/if}
            </span>
          </div>
        {/if}
        <div class="site">
          <div class="between">
            <b>{find.databasesName}</b>
            {#if setup.databases}
              {@render flag('check', find.ready, 'good')}
            {:else}
              {@render flag('dash', find.noDatabase)}
            {/if}
          </div>
          <small>{find.databasesGive}</small>
        </div>
        {#if kinds.includes('details') && !setup.databases}
          <Notice icon="warn" tone="warn" title={find.noDatabaseTitle} text={find.noDatabaseText}>
            {#snippet action()}
              <Button kind="link" onclick={() => onsettings('databases', kinds)}>
                {find.openSettings}
              </Button>
            {/snippet}
          </Notice>
        {/if}
        <Notice icon="shield" tone="good" title={find.keptTitle} text={find.keptText} />
      </aside>
    </div>
  {/if}
</div>
{#if setup}
  <footer class="task-dock">
    {#if unfinished}
      <Notice icon="warn" tone="warn" title={find.replacesTitle} text={find.replacesText} />
    {/if}
    <Button
      kind="primary"
      icon="search"
      disabled={!usable || !games.length || starting}
      onclick={start}
    >
      {find.start}
    </Button>
  </footer>
{/if}

{#if asking}
  <Consent site={asking} onanswer={answer} onclose={() => (asking = null)} />
{:else if reading}
  <Consent site={reading} onclose={() => (reading = null)} />
{/if}

<style>
  .games {
    display: grid;
    gap: 7px;
    margin: 0 0 7px;
    padding: 0;
  }
  .kind {
    min-height: 30px;
  }
  .site {
    display: grid;
    gap: 4px;
    padding-bottom: 12px;
    margin-bottom: 12px;
    border-bottom: 1px solid var(--line);
  }
  .flag {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 12px;
    color: var(--muted);
  }
  .flag.good {
    color: var(--good);
  }
  footer :global(.notice) {
    margin: 0;
    flex: 1 1 220px;
  }
  .well :global(.notice) {
    margin-top: 10px;
  }
</style>
