<script lang="ts">
  import { api } from '../../lib/api'
  import { mediaIcon, mediaName } from '../../lib/media'
  import { text } from '../../lib/text'
  import type { GameDetails, MediaType } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Icon from '../../parts/Icon.svelte'
  import VideoPlayer from './VideoPlayer.svelte'
  import { isPicture, mainOf } from './values'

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
  const haze = $derived(readable && file && isPicture(kind) ? small(kind) : scene)
  /** These fill the frame. The others are shown whole. */
  const fills = $derived(['screenshot', 'title_screen', 'fanart'].includes(kind))

  function step(by: number) {
    const at = kinds.indexOf(kind)
    kind = kinds[(at + by + kinds.length) % kinds.length]!
  }
</script>

<div class={['gallery', { video: kind === 'video' && readable }]}>
  {#if file && readable}
    {#if haze}<img class="haze" src={haze} alt="" />{/if}
    {#if kind === 'video'}
      {#key file.fileId}<VideoPlayer video={file} poster={scene} />{/key}
    {:else}
      <button
        type="button"
        class={['open', { fills }]}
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
    isolation: isolate;
    display: grid;
    place-items: center;
    height: var(--poster);
    overflow: hidden;
    background: var(--soft);
  }
  .gallery::after {
    content: '';
    position: absolute;
    inset: 0;
    z-index: -1;
    background: linear-gradient(0deg, #020b202c, transparent 80%);
  }
  .haze {
    position: absolute;
    inset: -20%;
    z-index: -1;
    width: 140%;
    height: 140%;
    object-fit: cover;
    filter: blur(20px) brightness(0.78);
    opacity: 0.86;
  }
  .open {
    display: grid;
    place-items: center;
    height: calc(var(--poster) - 24px);
    max-width: calc(100% - 96px);
    border-radius: 5px;
  }
  .open:not(:disabled):hover {
    background: none;
  }
  .open > img {
    display: block;
    max-width: 100%;
    height: calc(var(--poster) - 24px);
    object-fit: contain;
    filter: drop-shadow(0 7px 9px #04081980);
  }
  .open > .jacket {
    border-radius: 5px;
    filter: none;
    box-shadow:
      0 11px 23px -5px #040819a6,
      0 0 0 1px #ffffff50;
  }
  .fills {
    position: absolute;
    inset: 0;
    height: 100%;
    max-width: none;
    border-radius: 0;
  }
  .fills:focus-visible {
    outline-offset: -4px;
  }
  .fills > img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    filter: none;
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
    font-weight: 900;
    line-height: 1.05;
    letter-spacing: -0.025em;
  }
  .manual img {
    width: 100%;
    height: 46%;
    object-fit: cover;
  }
  .manual small {
    font-size: 6px;
    font-weight: 700;
    letter-spacing: 0.07em;
    text-transform: uppercase;
    color: inherit;
  }
  .placeholder {
    display: grid;
    justify-items: center;
    gap: 5px;
    padding-inline: 48px;
    text-align: center;
  }
  .placeholder > :global(svg) {
    color: var(--muted);
  }
  .prev,
  .next {
    position: absolute;
    top: calc(50% - 14px);
  }
  .prev {
    left: 13px;
  }
  .next {
    right: 13px;
  }
  /* Out of the way of the player's controls. */
  .video :is(.prev, .next) {
    top: 21%;
  }
  .prev :global(button),
  .next :global(button) {
    min-height: 0;
    border-radius: 50%;
    color: #fff;
    background: #10172b61;
  }
  .prev :global(button:not(:disabled):hover),
  .next :global(button:not(:disabled):hover) {
    background: #10172ba8;
  }
</style>
