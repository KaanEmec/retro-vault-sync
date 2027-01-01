<script lang="ts">
  import { api } from '../../lib/api'
  import { mediaIcon, mediaName } from '../../lib/media'
  import { text } from '../../lib/text'
  import type { GameDetails, MediaType } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Icon from '../../parts/Icon.svelte'
  import VideoPlayer from './VideoPlayer.svelte'
  import { mainOf } from './values'

  /** The main file of one kind, large enough to recognise the game. */
  interface Props {
    game: GameDetails
    /** Kinds to step through. */
    kinds: MediaType[]
    kind: MediaType
    /** Opens the shown picture or manual. */
    onopen: () => void
    onadd: () => void
  }
  let { game, kinds, kind = $bindable(), onopen, onadd }: Props = $props()

  const name = $derived(mediaName(kind, game.system))
  const file = $derived(mainOf(game.media, kind))
  /** Files whose picture could not be drawn. */
  let broken = $state.raw<number | null>(null)
  const readable = $derived(file && file.status !== 'missing' && file.fileId !== broken)

  const small = (kind: MediaType) => {
    const picture = mainOf(game.media, kind)
    return picture && picture.status !== 'missing' ? api.pictureUrl(picture.fileId, 'small') : null
  }
  /** Behind a video and on a manual, which have no picture of their own here. */
  const scene = $derived(small('screenshot') ?? small('cover'))

  function step(by: number) {
    const at = kinds.indexOf(kind)
    kind = kinds[(at + by + kinds.length) % kinds.length]!
  }
</script>

<div class={['gallery', { video: kind === 'video' && readable }]}>
  {#if file && readable}
    {#if kind === 'video'}
      {#key file.fileId}<VideoPlayer video={file} poster={scene} />{/key}
    {:else}
      <button
        type="button"
        class="open"
        aria-label={text.details.open(name)}
        title={text.details.open(name)}
        onclick={onopen}
      >
        {#if kind === 'manual'}
          <span class="manual">
            <b>{game.title}</b>
            {#if scene}<img src={scene} alt="" />{/if}
            <small>{text.details.booklet}</small>
          </span>
        {:else}
          <img
            class={{ jacket: kind === 'cover' }}
            src={small(kind)}
            alt=""
            onerror={() => (broken = file.fileId)}
          />
        {/if}
      </button>
    {/if}
  {:else}
    <div class="placeholder">
      <Icon name={mediaIcon(kind, game.system)} size={22} />
      <b>{file ? text.details.unreadable(name) : text.details.missingKind(name)}</b>
      <Button kind="link" icon="plus" onclick={onadd}>{text.details.addFile}</Button>
    </div>
  {/if}
  <div class="prev">
    <Button kind="icon" icon="prev" label={text.details.previous} onclick={() => step(-1)} />
  </div>
  <div class="next">
    <Button kind="icon" icon="next" label={text.details.next} onclick={() => step(1)} />
  </div>
</div>

<style>
  .gallery {
    position: relative;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    place-items: center;
    height: var(--poster);
    overflow: hidden;
    background: var(--soft);
    border-radius: var(--radius);
  }
  .open {
    display: grid;
    place-items: center;
    height: calc(var(--poster) - 16px);
    max-width: calc(100% - 88px);
    border-radius: 5px;
  }
  .open:not(:disabled):hover {
    background: none;
  }
  .open > img {
    display: block;
    max-width: 100%;
    height: calc(var(--poster) - 16px);
    object-fit: contain;
  }
  .open > .jacket {
    border-radius: 3px;
    box-shadow: 0 2px 6px #04081933;
  }
  .manual {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 7px;
    width: 99px;
    height: calc(var(--poster) - 24px);
    padding: 7px;
    overflow: hidden;
    text-align: center;
    color: #151a30;
    background: #fff7e8;
    box-shadow:
      1px 1px #ddd,
      2px 2px #fff9ee,
      0 7px 19px #0004;
  }
  .manual b {
    display: -webkit-box;
    overflow: hidden;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    font-weight: 650;
    line-height: 1.05;
    letter-spacing: -0.025em;
  }
  .manual img {
    width: 100%;
    min-height: 0;
    height: 38%;
    object-fit: cover;
  }
  .manual small {
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.07em;
    text-transform: uppercase;
    color: inherit;
  }
  .placeholder {
    display: grid;
    justify-items: center;
    gap: 3px;
    padding-inline: 42px;
    text-align: center;
  }
  .placeholder > :global(svg) {
    color: var(--muted);
  }
  .prev,
  .next {
    position: absolute;
    top: 50%;
    transform: translateY(-50%);
  }
  .prev {
    left: 8px;
  }
  .next {
    right: 8px;
  }
  /* Out of the way of the player's controls. */
  .video :is(.prev, .next) {
    top: 21%;
  }
  .prev :global(button),
  .next :global(button) {
    color: var(--text);
    background: var(--raised);
  }
  .prev :global(button:not(:disabled):hover),
  .next :global(button:not(:disabled):hover) {
    background: var(--line);
  }
</style>
