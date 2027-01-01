<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { arrive } from '../../lib/focus'
  import { number } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { ListOffer } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Icon from '../../parts/Icon.svelte'
  import ListGames from './ListGames.svelte'
  import NewList from './NewList.svelte'
  import OfferDialog from './OfferDialog.svelte'

  type ListsPlace = { name: 'lists'; list?: number }
  let { place }: { place: ListsPlace } = $props()
  const t = text.lists

  let making = $state<'hand' | 'rule' | null>(null)
  let offers = $state.raw<ListOffer[]>([])
  let reviewing = $state.raw<ListOffer | null>(null)

  const lists = $derived(app.summary?.gameLists ?? [])
  const shown = $derived(lists.find((list) => list.id === place.list) ?? lists[0])

  const load = (): Promise<unknown> =>
    api.listOffers().then(
      (all) => (offers = all),
      (error) => app.fail(error, load),
    )
  $effect(() => {
    // An import or a yes changes them.
    void app.summary
    void load()
  })

  let expanded = $state(false)
  function open(list: number) {
    expanded = false
    app.place = { name: 'lists', list }
  }
</script>

<div class="workspace">
  <div class="browser">
    <div class="top">
      <div class="line">
        <h2 {@attach arrive}>{t.title}</h2>
        <span class="count">{number(lists.length)}</span>
        <button
          class="toggle"
          type="button"
          aria-expanded={expanded}
          onclick={() => (expanded = !expanded)}
        >
          {t.mine}
          <Icon name="down" />
        </button>
      </div>
      <Button kind="primary" icon="plus" onclick={() => (making = 'hand')}>{t.new}</Button>
    </div>
    <div class={['choices', { expanded }]}>
      <section aria-label={t.mine}>
        <h3 class="kicker">{t.mine}</h3>
        {#each lists as list (list.id)}
          <button
            class={{ rule: !!list.rule }}
            type="button"
            aria-pressed={list.id === shown?.id}
            onclick={() => open(list.id)}
          >
            <Icon name={list.broken ? 'warn' : list.rule ? 'filter' : 'list'} />
            <span>
              <b>{list.name}</b>
              <small>
                {t.count(list)}{!list.broken && !list.rule ? ' · ' + t.hand : ''}
              </small>
            </span>
          </button>
        {:else}
          <p class="hint">{t.none}</p>
        {/each}
      </section>
      {#if offers.length}
        <section aria-label={t.offers}>
          <h3 class="kicker">{t.offers}</h3>
          {#each offers as offer (`${offer.sourceId} ${offer.name}`)}
            <button type="button" onclick={() => (reviewing = offer)}>
              <Icon name="import" />
              <span>
                <b>{offer.name}</b>
                <small>{t.offerText(offer.source, offer.games.length)}</small>
              </span>
            </button>
          {/each}
        </section>
      {/if}
      {#if shown}<small class="about">{t.intro}</small>{/if}
    </div>
  </div>
  {#if shown}
    {#key shown.id}
      <ListGames list={shown} />
    {/key}
  {:else}
    <div class="empty">
      <div class="start">
        <h3>{t.first}</h3>
        <p>{t.intro}</p>
        <div class="methods">
          <button type="button" onclick={() => (making = 'hand')}>
            <span class="symbol"><Icon name="list" size={24} /></span>
            <b>{t.handStart}<Icon name="arrow" /></b>
            <span>{t.handText}</span>
          </button>
          <button type="button" onclick={() => (making = 'rule')}>
            <span class="symbol"><Icon name="filter" size={24} /></span>
            <b>{t.ruleStart}<Icon name="arrow" /></b>
            <span>{t.ruleText}</span>
          </button>
        </div>
      </div>
    </div>
  {/if}
</div>

{#if making}
  <NewList games={[]} way={making} onclose={() => (making = null)} />
{/if}
{#if reviewing}
  <OfferDialog offer={reviewing} onclose={() => (reviewing = null)} />
{/if}

<style>
  .workspace {
    display: grid;
    grid-template-columns: clamp(208px, 19vw, 252px) minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr);
    flex: 1;
    min-height: 250px;
  }
  .browser {
    display: flex;
    flex-direction: column;
    background: var(--bar);
    border-right: 1px solid var(--line);
  }
  .top {
    display: grid;
    gap: 16px;
    padding: 20px 16px 16px;
  }
  .count {
    background: var(--soft);
    border-radius: 5px;
    padding: 2px 7px;
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
  }
  .choices {
    flex: 1;
    overflow: auto;
    padding: 4px 8px 16px;
  }
  .about {
    display: block;
    margin-top: 16px;
    padding: 14px 8px;
    border-top: 1px solid var(--line);
  }
  section + section {
    margin-top: 16px;
    border-top: 1px solid var(--line);
    padding-top: 16px;
  }
  .kicker {
    margin: 0 8px 6px;
  }
  button {
    width: 100%;
    display: flex;
    align-items: center;
    text-align: left;
    gap: 10px;
    padding: 10px;
  }
  .choices button :global(svg) {
    color: var(--accent);
  }
  .choices .rule :global(svg) {
    color: var(--info);
  }
  .choices section + section :global(svg) {
    color: var(--warn);
  }
  .top .toggle {
    display: none;
  }
  button[aria-pressed='true'] {
    background: var(--tint);
    box-shadow: inset 3px 0 var(--accent);
    color: var(--accent);
  }
  button[aria-pressed='true'] :global(svg) {
    color: inherit;
  }
  button small {
    display: block;
    margin-top: 3px;
    font-weight: 400;
  }
  .hint {
    margin: 0 8px;
  }
  .empty {
    display: flex;
    overflow: auto;
    padding: var(--panel);
  }
  .start {
    width: min(100%, 630px);
    margin: auto;
  }
  .start h3 {
    font-size: 24px;
    letter-spacing: -0.03em;
  }
  .start p {
    margin: 8px 0 22px;
    font-size: 14px;
    max-width: 58ch;
  }
  .methods {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 232px), 1fr));
    gap: 14px;
  }
  .methods button {
    flex-direction: column;
    align-items: flex-start;
    padding: 20px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--raised);
    font-weight: 400;
    line-height: 1.45;
    color: var(--muted);
  }
  .methods button:not(:disabled):hover {
    border-color: var(--accent);
    background: var(--bar);
  }
  .symbol {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    border-radius: 9px;
    background: var(--tint);
    color: var(--accent);
  }
  .methods button + button .symbol {
    color: var(--info);
    background: color-mix(in srgb, var(--info) 11%, var(--bg));
  }
  .methods b {
    display: flex;
    width: 100%;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    color: var(--text);
    font-size: 15px;
  }
  .methods b :global(svg) {
    color: var(--accent);
  }
  @media (max-width: 730px), (max-height: 540px) {
    .about {
      display: none;
    }
  }
  @media (max-width: 730px) {
    .workspace {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: auto minmax(0, 1fr);
      min-height: 410px;
    }
    .browser {
      border-right: 0;
      border-bottom: 1px solid var(--line);
    }
    .top {
      display: flex;
      align-items: center;
      justify-content: space-between;
      padding: 10px var(--panel);
    }
    .top h2,
    .count,
    .choices:not(.expanded) {
      display: none;
    }
    .top .toggle {
      display: flex;
      background: var(--raised);
      border: 1px solid var(--line);
      padding: 6px 10px;
      width: auto;
      min-height: var(--control);
    }
    .choices {
      flex: none;
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(min(100%, 185px), 1fr));
      max-height: clamp(92px, 19vh, 160px);
      padding: 2px 8px 6px;
    }
    section + section {
      margin: 0;
      border: 0;
      padding: 0;
    }
    .choices button {
      padding: 7px 9px;
    }
  }
  @media (max-width: 540px), (max-height: 500px) {
    .methods button {
      display: grid;
      grid-template-columns: auto 1fr;
      gap: 3px 12px;
      padding: 12px;
    }
    .symbol {
      grid-row: span 2;
    }
    .start h3 {
      font-size: 20px;
    }
    .start p {
      margin-bottom: 12px;
    }
  }
  @media (max-width: 730px) and (max-height: 520px) {
    /* Short windows scroll the workspace once, without a second tiny view of the games. */
    .workspace {
      flex: none;
      grid-template-rows: auto auto;
      min-height: 0;
    }
  }
</style>
