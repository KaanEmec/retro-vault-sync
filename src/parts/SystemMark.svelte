<script lang="ts">
  import { systemMark } from '../lib/systems'

  /** The compact mark of a system in mixed lists. `name` is for hovering and reading aloud. */
  let { system, name }: { system: string; name?: string } = $props()
  const mark = $derived(systemMark(system))
</script>

<span style:--mark="var(--mark-{mark.colour})" title={name}>
  <abbr aria-hidden={name ? true : undefined}>{mark.short}</abbr>
  {#if name}<i class="sr-only">{name}</i>{/if}
</span>

<style>
  span {
    display: inline-flex;
    justify-content: center;
    align-items: center;
    width: 56px;
    height: 23px;
    flex: none;
    overflow: hidden;
    font: 650 11px/1.1 var(--font);
    letter-spacing: 0.035em;
    color: var(--mark);
    background: color-mix(in srgb, var(--mark) 12%, var(--bg));
    border-radius: 4px;
  }
  :global(:where(.w480)) span {
    width: 51px;
  }
</style>
