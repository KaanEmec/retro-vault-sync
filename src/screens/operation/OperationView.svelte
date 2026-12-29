<script lang="ts">
  import type { Place } from '../../lib/app.svelte'
  import { text } from '../../lib/text'

  let { place: _ }: { place: Extract<Place, { name: 'operation' }> } = $props()
</script>

<div class="stage">
  <div class="heading"><h2>{text.progress.copying}</h2></div>
  <p>{text.shell.notBuilt}</p>
</div>
