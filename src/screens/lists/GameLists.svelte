<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { arrive } from '../../lib/focus'
  import { text } from '../../lib/text'
  import type { ListOffer } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Row from '../../parts/Row.svelte'
  import ListGames from './ListGames.svelte'
  import NewList from './NewList.svelte'
  import OfferDialog from './OfferDialog.svelte'

  type ListsPlace = { name: 'lists'; list?: number }
  let { place }: { place: ListsPlace } = $props()
  const t = text.lists

  let making = $state(false)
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

  const open = (list: number) => (app.place = { name: 'lists', list })
</script>

<div class="page">
  <div class="heading">
    <div>
      <h2 {@attach arrive}>{t.title}</h2>
      <p>{t.intro}</p>
    </div>
    <Button kind="primary" icon="plus" onclick={() => (making = true)}>{t.new}</Button>
  </div>
  <div class={['split', { browse: !!shown }]}>
    <div>
      <section class="part" aria-label={t.mine}>
        <h3 class="kicker">{t.mine}</h3>
        {#each lists as list (list.id)}
          <Row
            icon="list"
            title={list.name}
            text={t.count(list)}
            chosen={list.id === shown?.id}
            onclick={() => open(list.id)}
          />
        {:else}
          <p>{t.none}</p>
        {/each}
      </section>
      {#if offers.length}
        <section class="part" aria-label={t.offers}>
          <h3 class="kicker">{t.offers}</h3>
          {#each offers as offer (`${offer.sourceId} ${offer.name}`)}
            <Row
              icon="import"
              title={offer.name}
              text={t.offerText(offer.source, offer.games.length)}
              onclick={() => (reviewing = offer)}
            />
          {/each}
        </section>
      {/if}
    </div>
    {#if shown}
      {#key shown.id}
        <ListGames list={shown} />
      {/key}
    {/if}
  </div>
</div>

{#if making}
  <NewList games={[]} onclose={() => (making = false)} />
{/if}
{#if reviewing}
  <OfferDialog offer={reviewing} onclose={() => (reviewing = null)} />
{/if}

<style>
  @media (min-width: 696px) {
    .browse {
      grid-template-columns: minmax(210px, 1fr) minmax(320px, 1.5fr);
    }
  }
</style>
