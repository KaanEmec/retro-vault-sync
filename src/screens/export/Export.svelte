<script lang="ts">
  import type { Place } from '../../lib/app.svelte'
  import { text } from '../../lib/text'

  let { place: _ }: { place: Extract<Place, { name: 'export' }> } = $props()
</script>

<div class="stage">
  <div class="heading"><h2>{text.export.title}</h2></div>
  <p>{text.shell.notBuilt}</p>
</div>
