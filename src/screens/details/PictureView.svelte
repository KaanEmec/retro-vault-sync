<script lang="ts">
  import { tick, untrack } from 'svelte'
  import { api } from '../../lib/api'
  import { mediaName } from '../../lib/media'
  import { errorText, text } from '../../lib/text'
  import type { GameDetails, MediaType } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Notice from '../../parts/Notice.svelte'
  import Status from '../../parts/Status.svelte'
  import { isPicture, mainOf, mediaFacts } from './values'

  /** The original pictures of a game, one at a time and as large as the window allows. */
  interface Props {
    game: GameDetails
    /** The kind whose main picture is shown first. */
    kind: MediaType
    onchange: (game: GameDetails) => void
    onclose: () => void
  }
  let { game, kind, onchange, onclose }: Props = $props()

  let fileId = $state(untrack(() => mainOf(game.media, kind)?.id))
  let problem = $state.raw<{ title: string; text: string } | null>(null)
  let busy = $state(false)

  const pictures = $derived(game.media.filter((file) => isPicture(file.kind)))
  const at = $derived(
    Math.max(
      0,
      pictures.findIndex((file) => file.id === fileId),
    ),
  )
  const file = $derived(pictures[at])
  /** Also true for a screenshot that is used as the cover, and for every other cover. */
  const isCover = $derived(
    file?.kind === 'cover' || mainOf(game.media, 'cover')?.fileId === file?.fileId,
  )
  let broken = $state<number | null>(null)
  let steps = $state<HTMLElement>()

  function step(by: number) {
    fileId = pictures[(at + by + pictures.length) % pictures.length]?.id
    problem = null
  }
  function onkeydown(event: KeyboardEvent) {
    if (event.key === 'ArrowLeft') step(-1)
    else if (event.key === 'ArrowRight') step(1)
  }

  async function use(mediaId: number, kind: MediaType) {
    if (busy) return
    busy = true
    problem = null
    try {
      onchange(await api.setMainMedia(mediaId, kind))
      // The button that had the focus is gone.
      await tick()
      steps?.querySelector('button')?.focus()
    } catch (error) {
      problem = errorText(error)
    }
    busy = false
  }
</script>

<!-- Before the dialog, which keeps its keys to itself. -->
<svelte:window onkeydowncapture={onkeydown} />

{#if file}
  {const name = $derived(mediaName(file.kind, game.system))}
  <Dialog wide title="{name} · {game.title}" {onclose}>
    <div class="picture">
      {#if file.status === 'missing' || broken === file.fileId}
        <p>{text.details.unreadable(name)}</p>
      {:else}
        <img
          src={api.pictureUrl(file.fileId, 'full')}
          alt="{name} · {game.title}"
          onerror={() => (broken = file.fileId)}
        />
      {/if}
    </div>
    <div class="between">
      <div>
        <b>{file.name}</b>
        <small>{mediaFacts(file)}</small>
        {#if file.status !== 'verified'}<Status status={file.status} />{/if}
      </div>
      {#if pictures.length > 1}
        <div class="line" bind:this={steps}>
          <Button
            kind="icon"
            icon="prev"
            label={text.details.previousPicture}
            onclick={() => step(-1)}
          />
          <small aria-live="polite">{text.details.position(at + 1, pictures.length)}</small>
          <Button
            kind="icon"
            icon="next"
            label={text.details.nextPicture}
            onclick={() => step(1)}
          />
        </div>
      {/if}
    </div>
    {#if problem}
      <Notice icon="missing" tone="bad" role="alert" title={problem.title} text={problem.text} />
    {/if}
    {#if !file.main || !isCover}
      <div class="actions">
        {#if !file.main}
          <Button onclick={() => use(file.id, file.kind)}>{text.details.useAsMain}</Button>
        {/if}
        {#if !isCover}
          <Button icon="cover" onclick={() => use(file.id, 'cover')}>
            {text.details.useAsCover}
          </Button>
        {/if}
      </div>
    {/if}
  </Dialog>
{/if}

<style>
  .picture {
    display: grid;
    place-items: center;
    min-height: 160px;
    margin: 16px 0;
    padding: 12px;
    border-radius: 9px;
    background: var(--soft);
  }
  img {
    display: block;
    max-width: 100%;
    max-height: clamp(160px, 100vh - 260px, 68vh);
    object-fit: contain;
  }
  small {
    display: block;
    margin-top: 3px;
  }
  .line small {
    margin-top: 0;
  }
</style>
