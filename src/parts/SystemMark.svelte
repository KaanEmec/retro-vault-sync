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
    position: relative;
    display: inline-flex;
    justify-content: center;
    align-items: center;
    width: 56px;
    height: 23px;
    flex: none;
    padding-right: 8px;
    overflow: hidden;
    font: 800 11px/1.1 var(--font);
    letter-spacing: 0.035em;
    color: var(--mark);
    background: color-mix(in srgb, var(--mark) 12%, var(--bg));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--mark) 32%, transparent);
    border-radius: 5px;
  }
  span::after {
    content: '';
    position: absolute;
    inset: -2px 1px -2px auto;
    transform: skew(-16deg);
    width: 3px;
    box-shadow: -5px 0 0 currentColor;
    background: currentColor;
    opacity: 0.68;
  }
  @container list (max-width: 480px) {
    span {
      width: 51px;
      font-size: 10.5px;
    }
  }
</style>
