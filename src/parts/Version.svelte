<script lang="ts">
  import { api } from '../lib/api'
  import { app } from '../lib/app.svelte'
  import { text } from '../lib/text'

  let version = $state('')
  api.appInfo().then(
    (info) => (version = info.version),
    (error) => app.fail(error),
  )
</script>

{#if version}<p class="muted">{text.common.version(version)}</p>{/if}
