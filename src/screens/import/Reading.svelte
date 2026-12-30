<script lang="ts">
  import { arrive } from '../../lib/focus'
  import { text } from '../../lib/text'
  import Button from '../../parts/Button.svelte'
  import Progress from '../../parts/Progress.svelte'
  import SystemMark from '../../parts/SystemMark.svelte'
  import Dock from './Dock.svelte'
  import { wizard } from './wizard.svelte'

  /** While the source is read: what was found, and each system lights up when it is done. */
  let { name }: { name: string } = $props()
  const title = $derived(text.import.scanning(name))
  const progress = $derived(wizard.progress)
</script>

<section class="body">
  <div>
    <h2 {@attach arrive}>{title}</h2>
    <p class="lead" role="status">
      {text.import.found(progress?.systems ?? 0, progress?.games ?? 0)}
    </p>
  </div>
  <Progress label={title} value={progress?.done ?? 0} total={progress?.total ?? 0} />
  <div class="marks" aria-hidden="true">
    {#each wizard.read as system, i (system)}
      <span class={{ busy: i === wizard.read.length - 1 }}><SystemMark {system} /></span>
    {/each}
  </div>
  <p class="note">{text.import.whereText}</p>
</section>
<Dock>
  <Button onclick={() => wizard.cancel()}>{text.import.cancelScan}</Button>
</Dock>

<style>
  .marks {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .busy {
    opacity: 0.35;
  }
</style>
