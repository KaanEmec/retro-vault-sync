<script lang="ts">
  import { arrive } from '../../lib/focus'
  import { text } from '../../lib/text'
  import type { TaskProgress } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Progress from '../../parts/Progress.svelte'

  interface Props {
    name: string
    progress: TaskProgress | null
    oncancel: () => void
  }
  let { name, progress, oncancel }: Props = $props()
  const title = $derived(text.import.scanning(name))
</script>

<div class="stage welcome">
  <div class="kicker">{text.import.readOnly}</div>
  <h2 {@attach arrive}>{title}</h2>
  <p>{text.import.scanText}</p>
  <Progress label={title} value={progress?.done ?? 0} total={progress?.total ?? 0} />
  <p>{text.import.found(progress?.systems ?? 0, progress?.games ?? 0)}</p>
  <div class="actions">
    <Button icon="close" onclick={oncancel}>{text.import.cancelScan}</Button>
  </div>
</div>
