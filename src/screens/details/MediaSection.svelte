<script lang="ts">
  import type { Snippet } from 'svelte'
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { mediaName } from '../../lib/media'
  import { text } from '../../lib/text'
  import type { GameDetails, MediaType } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Icon from '../../parts/Icon.svelte'
  import { mainOf, mediaFacts } from './values'

  /** Which media the game has. Choosing a kind shows it in the gallery. */
  interface Props {
    game: GameDetails
    kinds: MediaType[]
    kind: MediaType
    onmanage: () => void
    children: Snippet
  }
  let { game, kinds, kind = $bindable(), onmanage, children }: Props = $props()

  const files = (kind: MediaType) => game.media.filter((file) => file.kind === kind).length
  const shown = $derived(mainOf(game.media, kind))
</script>

<section>
  <div class="kicker between">
    <h4>{text.details.media}</h4>
    <span>{text.details.filled(kinds.filter(files).length, kinds.length)}</span>
  </div>
  {@render children()}
  <div class="assets">
    {#each kinds as each (each)}
      {const name = $derived(mediaName(each, game.system))}
      {const count = $derived(files(each))}
      <button
        type="button"
        class={{ missing: !count }}
        aria-pressed={kind === each}
        aria-label={(count ? text.details.preview(name) : text.details.missingKind(name)) +
          (count > 1 ? ` · ${count}` : '')}
        onclick={() => (kind = each)}
      >
        <Icon name={count ? 'check' : 'dash'} size={14} />
        <span>{name}{count > 1 ? ` · ${count}` : ''}</span>
      </button>
    {/each}
    <button type="button" class="manage" title={text.details.manageTitle} onclick={onmanage}>
      <Icon name="plus" size={14} />
      {text.details.manage}
    </button>
  </div>
  {#if shown}
    <small class="facts">
      {mediaFacts(shown)}
      {#if kind === 'video'}
        <Button kind="link" onclick={() => api.openFile(shown.fileId).catch(app.fail.bind(app))}>
          {text.details.ownPlayer}
        </Button>
      {/if}
    </small>
  {/if}
</section>

<style>
  .assets {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 114px), 1fr));
    gap: 5px;
    margin-top: 8px;
  }
  button {
    display: flex;
    align-items: center;
    gap: 5px;
    min-height: var(--compact);
    padding: 4px 6px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--raised);
    font-size: 12px;
    font-weight: 490;
    text-align: left;
  }
  button > :global(svg) {
    color: var(--good);
    stroke-width: 2.4;
  }
  .missing {
    background: transparent;
    border-style: dashed;
    color: var(--muted);
  }
  .missing > :global(svg) {
    color: inherit;
    opacity: 0.8;
  }
  button[aria-pressed='true'] {
    border-color: var(--accent);
    background: var(--tint);
    color: var(--accent);
  }
  .manage,
  .manage > :global(svg) {
    color: var(--accent);
    background: none;
  }
  .facts {
    display: block;
    margin-top: 9px;
  }
</style>
