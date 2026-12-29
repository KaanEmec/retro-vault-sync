<script lang="ts">
  import { markedMedia, mediaIcon, mediaName } from '../../lib/media'
  import { text } from '../../lib/text'
  import type { GameRow, MediaType } from '../../lib/types'
  import Icon from '../../parts/Icon.svelte'

  /** Which media a game has. Filled is present, a dashed outline is missing. */
  interface Props {
    game: GameRow
    /** Only the marks of the focused row can be reached with Tab. */
    tabindex: number
    onopen: (kind: MediaType) => void
  }
  let { game, tabindex, onopen }: Props = $props()
</script>

{#each markedMedia as kind (kind)}
  {const name = $derived(mediaName(kind, game.system))}
  {const present = $derived(game.media.includes(kind))}
  <button
    type="button"
    class={{ present }}
    aria-label={text.vault.mark(name, present, game.title)}
    {tabindex}
    onclick={(event) => {
      event.stopPropagation()
      onopen(kind)
    }}
  >
    <Icon name={mediaIcon(kind, game.system)} />
  </button>
{/each}

<style>
  button {
    position: relative;
    display: grid;
    place-items: center;
    flex: 0 1 28px;
    height: 30px;
    border-radius: 5px;
    color: var(--absent);
  }
  button :global(svg) {
    stroke-dasharray: 3.3 2.5;
  }
  .present {
    color: var(--present);
  }
  .present :global(svg) {
    fill: currentColor;
    fill-opacity: 0.48;
    stroke-dasharray: none;
  }
  button:is(:hover, :focus-visible) {
    color: var(--accent);
    background: var(--bar);
  }
  /* Beside the mark, because the list cuts off what is above its first row. */
  button:is(:hover, :focus-visible)::after {
    content: attr(aria-label);
    position: absolute;
    z-index: 5;
    top: 0;
    right: calc(100% + 4px);
    width: max-content;
    max-width: 186px;
    padding: 6px 9px;
    font-size: 11.5px;
    text-align: left;
    color: var(--text);
    background: var(--raised);
    border: 1px solid var(--line);
    border-radius: 6px;
    box-shadow: 0 3px 18px #0003;
    pointer-events: none;
  }
  /* Same width as `stacked` in GameTable: the marks are at the left there. */
  @container list (max-width: 605px) {
    button {
      flex-basis: 30px;
      height: 26px;
    }
    button:is(:hover, :focus-visible)::after {
      right: auto;
      left: calc(100% + 4px);
    }
  }
</style>
