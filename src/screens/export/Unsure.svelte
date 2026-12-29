<script lang="ts">
  import { text } from '../../lib/text'
  import Dialog from '../../parts/Dialog.svelte'
  import Notice from '../../parts/Notice.svelte'
  import Row from '../../parts/Row.svelte'
  import type { Product } from './targets'
  import { task } from './task.svelte'

  let { software, onclose }: { software: Product[]; onclose: () => void } = $props()

  function choose(product: string) {
    task.chooseProduct(product)
    onclose()
  }
</script>

<Dialog title={text.export.unsureTitle} {onclose}>
  <p>{text.export.unsureText}</p>
  <Notice icon="shield" title={text.export.stillUnsure} text={text.export.stillUnsureText} />
  {#each software as { product, name, runsOn } (product)}
    <Row
      icon={runsOn.includes('card') ? 'sd' : 'drive'}
      title={name}
      text={runsOn.map((system) => text.export.runsOn[system] ?? system).join(', ')}
      onclick={() => choose(product)}
    />
  {/each}
</Dialog>
