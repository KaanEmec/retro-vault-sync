<script lang="ts">
  import { text } from '../../lib/text'
  import Version from '../../parts/Version.svelte'
</script>

<div class="page">
  <div class="heading"><h2>{text.settings.title}</h2></div>
  <p>{text.shell.notBuilt}</p>
  <Version />
</div>
