<script lang="ts">
  import { dateTime } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { Backup } from '../../lib/types'
  import Row from '../../parts/Row.svelte'

  /** Backups to choose from, the newest first. */
  interface Props {
    backups: Backup[]
    disabled?: boolean
    onchoose: (backup: Backup) => void
  }
  let { backups, disabled, onchoose }: Props = $props()
</script>

{#each backups as backup (backup.id)}
  <Row
    icon="undo"
    title={dateTime(backup.madeAt)}
    text={text.start.backup(backup.games, backup.later, backup.beforeRestore)}
    {disabled}
    onclick={() => onchoose(backup)}
  />
{/each}
