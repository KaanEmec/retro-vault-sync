<script lang="ts">
  import { text } from '../../lib/text'
  import type { ImportPlan } from '../../lib/types'
  import Info from '../../parts/Info.svelte'

  /** System files and settings that come along, and what stays behind. */
  let { plan }: { plan: ImportPlan } = $props()

  /** The first names of a list, and how many follow. */
  function some(names: string[], all = names.length) {
    const shown = names.slice(0, 3)
    const more = all - shown.length
    return shown.join(', ') + (more > 0 ? text.import.andMore(more) : '')
  }
</script>

{#if plan.systemFiles.length}
  <Info name={text.import.systemFiles} value={some(plan.systemFiles)} />
{/if}
{#if plan.settings.length}
  <Info name={text.import.emulatorSettings} value={some(plan.settings)} />
{/if}
{#if plan.excluded.length}
  <section class="part">
    <div class="kicker">{text.import.staysBehind}</div>
    {#each plan.excluded as { reason, files, examples } (reason)}
      <Info name={text.import.excluded[reason]} value={some(examples, files)} />
    {/each}
  </section>
{/if}
