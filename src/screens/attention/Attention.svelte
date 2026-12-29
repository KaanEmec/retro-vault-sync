<script lang="ts">
  import type { Place } from '../../lib/app.svelte'
  import { text } from '../../lib/text'

  let { place: _ }: { place: Extract<Place, { name: 'attention' }> } = $props()
</script>

<div class="page">
  <div class="heading"><h2>{text.attention.title}</h2></div>
  <p>{text.shell.notBuilt}</p>
</div>
