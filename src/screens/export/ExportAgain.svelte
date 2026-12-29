<script lang="ts">
  import { text } from '../../lib/text'
  import type { Report } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import { task } from './task.svelte'

  /** For the report of an export: leads back to Export with the same choices. */
  let { report }: { report: Report } = $props()
</script>

<Button icon="export" onclick={() => task.again(report)}>{text.export.again}</Button>
