<script lang="ts">
  import { app, type Place } from '../../lib/app.svelte'
  import { isFree } from '../../lib/keys'
  import { text } from '../../lib/text'
  import TaskHead from '../../parts/TaskHead.svelte'
  import Results from './Results.svelte'
  import Running from './Running.svelte'
  import Setup from './Setup.svelte'
  import { find } from './words'

  /** Find artwork and details: what to look for, how far it is, and what it found. A running
   *  lookup goes on when the person leaves. */
  let { place }: { place: Extract<Place, { name: 'find' }> } = $props()

  /** A new lookup starts with what to look for. */
  let choosing = $derived(!!place.games)
  /** The results while it still runs. */
  let early = $state(false)
  const status = $derived(app.lookup)
  const ended = $derived(status?.state === 'finished' || status?.state === 'undone')
  const step = $derived(choosing ? 0 : ended || early ? 2 : 1)

  function onkeydown(event: KeyboardEvent) {
    if (event.key !== 'Escape' || !isFree(event) || document.querySelector('dialog[open]')) return
    event.preventDefault()
    app.backToVault()
  }
</script>

<svelte:window {onkeydown} />
<TaskHead
  title={find.title}
  icon="search"
  context={text.common.games(choosing ? (place.games?.length ?? 0) : (status?.games ?? 0))}
  steps={find.steps}
  {step}
>
  {#if choosing && place.games}
    <Setup
      games={place.games}
      scope={place.scope ?? 'ticked'}
      before={place.kinds}
      onsettings={(page, kinds) => {
        app.place = { ...place, kinds }
        app.go({ name: 'settings', page, back: true })
      }}
      onstarted={() => {
        choosing = false
        early = false
      }}
    />
  {:else if !status}
    <div class="stage welcome"><p>{find.noGames}</p></div>
  {:else if step === 1}
    <Running {status} onresults={() => (early = true)} />
  {:else}
    <Results
      {status}
      onprogress={() => (early = false)}
      onagain={(games) => app.go({ name: 'find', games, scope: status.scope })}
    />
  {/if}
</TaskHead>
