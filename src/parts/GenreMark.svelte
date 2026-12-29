<script lang="ts">
  import { genreMark } from '../lib/genres'
  import { text } from '../lib/text'
  import Icon from './Icon.svelte'

  /** The coloured label of a genre. The source's own text is kept as its tooltip. */
  let { genre }: { genre: string | null } = $props()
  const mark = $derived(genre ? genreMark(genre) : null)
</script>

<span
  class={{ known: mark }}
  style:--mark={mark ? `var(--mark-${mark.colour})` : undefined}
  title={genre ?? undefined}
>
  <Icon name={mark?.icon ?? 'dash'} size={15} />
  <i>{mark?.name ?? genre ?? text.common.unknown}</i>
</span>

<style>
  span {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 100%;
    padding: 5px 8px;
    border-radius: 7px;
    font-size: 12px;
    font-weight: 610;
    line-height: 1.3;
    color: var(--muted);
    border: 1px solid var(--line);
  }
  .known {
    color: var(--mark);
    background: color-mix(in srgb, var(--mark) 12%, var(--bg));
    border-color: color-mix(in srgb, var(--mark) 24%, transparent);
  }
  i {
    font-style: normal;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  @container list (max-width: 405px) {
    span {
      padding: 5px 4px;
      gap: 4px;
      font-size: 11px;
    }
  }
</style>
