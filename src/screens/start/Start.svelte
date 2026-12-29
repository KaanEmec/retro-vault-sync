<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import type { VaultState } from '../../lib/types'
  import Row from '../../parts/Row.svelte'
  import Version from '../../parts/Version.svelte'

  let { state: _ }: { state: VaultState } = $props()

  async function open() {
    try {
      const path = await api.pickFolder(text.start.open)
      if (path) await app.setVault(await api.openVault(path))
    } catch (error) {
      app.fail(error)
    }
  }
</script>

<div class="stage welcome">
  <h2>{text.start.title}</h2>
  <p>{text.start.text}</p>
  <Row
    icon="import"
    title={text.start.import}
    text={text.start.importText}
    onclick={() => app.go({ name: 'import' })}
  />
  <Row icon="folder" title={text.start.open} text={text.start.openText} onclick={open} />
  <Version />
</div>
