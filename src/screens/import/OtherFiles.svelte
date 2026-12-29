<script lang="ts">
  import { text } from '../../lib/text'
  import type { ImportPlan } from '../../lib/types'
  import Info from '../../parts/Info.svelte'
  import Tick from '../../parts/Tick.svelte'

  /** Media, system files and settings that come along, and what stays behind. */
  interface Props {
    plan: ImportPlan
    includeVideos: boolean
    onvideos: (include: boolean) => void
  }
  let { plan, includeVideos, onvideos }: Props = $props()

  const videos = $derived(plan.media.find((item) => item.kind === 'video'))
  const media = $derived(plan.media.filter((item) => item.kind !== 'video'))
  // Without videos the plan doesn't list them. The tick must stay to bring them back.
  const askVideos = $derived(videos !== undefined || !includeVideos)

  /** The first names of a list, and how many follow. */
  function some(names: string[], all = names.length) {
    const shown = names.slice(0, 3)
    const more = all - shown.length
    return shown.join(', ') + (more > 0 ? text.import.andMore(more) : '')
  }
</script>

{#if askVideos || media.length || plan.systemFiles.length || plan.settings.length}
  <section class="part">
    <div class="kicker">{text.import.otherFiles}</div>
    {#if askVideos}
      <div class="between">
        <Tick label={text.import.videos} checked={includeVideos} ontick={onvideos} />
        <span>
          {videos ? text.import.files(videos.files, videos.bytes) : text.import.leftOut}
        </span>
      </div>
    {/if}
    {#each media as { kind, files, bytes } (kind)}
      <Info name={text.media[kind]} value={text.import.files(files, bytes)} />
    {/each}
    {#if plan.systemFiles.length}
      <Info name={text.import.systemFiles} value={some(plan.systemFiles)} />
    {/if}
    {#if plan.settings.length}
      <Info name={text.import.settings} value={some(plan.settings)} />
    {/if}
  </section>
{/if}
{#if plan.excluded.length}
  <section class="part">
    <div class="kicker">{text.import.staysBehind}</div>
    {#each plan.excluded as { reason, files, examples } (reason)}
      <Info name={text.import.excluded[reason]} value={some(examples, files)} />
    {/each}
  </section>
{/if}

<style>
  .between {
    margin: 8px 0;
  }
</style>
