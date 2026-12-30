<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { bytes } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { MediaFile } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Icon from '../../parts/Icon.svelte'
  import { clock } from './values'

  /** Before Play only the beginning is read, for the duration. `poster` is a picture of the game. */
  let { video, poster }: { video: MediaFile; poster: string | null } = $props()
  let phase = $state<'waiting' | 'playing' | 'failed'>('waiting')
  let duration = $state<number | null>(null)
</script>

{#if phase === 'playing'}
  <!-- svelte-ignore a11y_media_has_caption, a11y_autoplay: clips have none, and Play was pressed -->
  <video
    src={api.pictureUrl(video.fileId, 'full')}
    controls
    autoplay
    aria-label={video.name}
    onerror={() => (phase = 'failed')}
    onkeydown={(event) => event.stopPropagation()}
  ></video>
{:else}
  <div class="movie">
    {#if poster}<img src={poster} alt="" />{/if}
    {#if phase === 'failed'}
      <div class="failed" role="status">
        <Icon name="video" size={22} />
        <b>{text.details.noPlayback}</b>
        <Button kind="link" onclick={() => api.openFile(video.fileId).catch(app.fail.bind(app))}>
          {text.details.ownPlayer}
        </Button>
      </div>
    {:else}
      <div class="player">
        <Button
          kind="icon"
          icon="play"
          label={text.details.play}
          onclick={() => (phase = 'playing')}
        />
        <span>
          {[duration && clock(duration), bytes(video.bytes)].filter(Boolean).join(' · ')}
        </span>
        <video
          hidden
          muted
          preload="metadata"
          src={api.pictureUrl(video.fileId, 'full')}
          onloadedmetadata={({ currentTarget: { duration: seconds } }) => {
            // A recording without an end has no duration.
            duration = Number.isFinite(seconds) ? seconds : null
          }}
        ></video>
      </div>
    {/if}
  </div>
{/if}

<style>
  video,
  .movie {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    background: #11151f;
    color: #fff;
  }
  img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .player {
    position: absolute;
    inset: auto 0 0;
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 14px 8px 2px;
    font-size: 11px;
    background: linear-gradient(transparent, #090b18da);
  }
  .player :global(button) {
    color: #fff;
  }
  .player :global(button:hover) {
    background: #0004;
  }
  .failed {
    position: absolute;
    inset: 0;
    display: grid;
    place-content: center;
    justify-items: center;
    gap: 5px;
    padding-inline: 48px;
    text-align: center;
    background: #11151fd9;
  }
  .failed :global(button) {
    color: #81d9fb;
  }
</style>
