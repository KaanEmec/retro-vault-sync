<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { bytes } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { GameDetails, MediaType } from '../../lib/types'
  import Status from '../../parts/Status.svelte'

  /** Everything about the focused game: beside the list, under it, or in a dialog. */
  interface Props {
    gameId: number
    layout: 'side' | 'bottom' | 'dialog'
    /** The kind of media to show first. */
    media?: MediaType
  }
  let { gameId, layout, media }: Props = $props()
  let game = $state.raw<GameDetails | null>(null)

  $effect(() => {
    let current = true
    // Also runs after every change of the library, because the summary is new then.
    void app.summary
    api.gameDetails(gameId).then(
      (details) => current && (game = details),
      (error) => current && app.fail(error),
    )
    return () => (current = false)
  })
</script>

<aside class={layout} aria-label={text.details.label}>
  {#if game}
    <h3>{game.title}</h3>
    <small>
      {[app.systemName(game.system), game.region, bytes(game.bytes)].filter(Boolean).join(' · ')}
    </small>
    <p><Status status={game.status} missingDisc={game.missingDisc} /></p>
    {#if media}<p>{text.media[media]}</p>{/if}
  {/if}
</aside>

<style>
  aside {
    flex: 0 0 clamp(278px, 26.5cqw, 356px);
    padding: 18px;
    overflow-y: auto;
    background: var(--bar);
    border-left: 1px solid var(--line);
  }
  h3 {
    font-size: 20px;
  }
  p {
    margin-block: 8px;
  }
  .bottom {
    flex: 0 1 auto;
    max-height: 45%;
    border-left: 0;
    border-top: 1px solid var(--line);
  }
  .dialog {
    padding: 0;
    background: none;
    border: 0;
  }
  @container stage (max-width: 1020px) {
    .side {
      flex-basis: 264px;
      padding: 14px;
    }
  }
  /* Under the list in a narrow window. */
  @container stage (max-width: 675px) {
    .side {
      flex: 0 0 auto;
      max-height: 38%;
      border-left: 0;
      border-top: 1px solid var(--line);
    }
  }
</style>
