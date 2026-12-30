<script lang="ts">
  import { text } from '../../lib/text'
  import Progress from '../../parts/Progress.svelte'

  /** How much of a drive the export takes. */
  interface Props {
    /** Says which drive it is, when there are several. */
    path?: string
    size: number
    free: number
    over: boolean
  }
  let { path, size, free, over }: Props = $props()
</script>

{#if path}<span class="mono">{path}</span>{/if}
<div class="meter">
  <Progress
    label={path ? `${text.export.space}: ${path}` : text.export.space}
    value={size}
    total={Math.max(1, free)}
    tone={over ? 'bad' : 'accent'}
  />
</div>
<small>
  {text.export.free(free)} · {over ? text.export.noFit : text.export.left(free - size)}
</small>

<style>
  .meter {
    margin: 13px 0 8px;
  }
  small {
    display: block;
    margin-bottom: 8px;
  }
</style>
