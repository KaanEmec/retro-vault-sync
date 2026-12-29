<script lang="ts">
  import type { Place } from '../../lib/app.svelte'
  import { text } from '../../lib/text'

  let { place: _ }: { place: Extract<Place, { name: 'system-files' }> } = $props()
</script>

<div class="page">
  <div class="heading"><h2>{text.systemFiles.title}</h2></div>
  <p>{text.shell.notBuilt}</p>
</div>
