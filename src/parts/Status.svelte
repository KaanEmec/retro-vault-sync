<script lang="ts">
  import type { FileStatus } from '../lib/types'
  import { text } from '../lib/text'
  import Icon from './Icon.svelte'

  /** The file status of a game or file, as icon, colour and word. */
  let { status, missingDisc = null }: { status: FileStatus; missingDisc?: number | null } = $props()
</script>

<span class={status}>
  <Icon name={status} size={14} />
  {missingDisc ? text.status.discMissing : text.status[status]}
</span>

<style>
  span {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    font-weight: 470;
    line-height: 1.3;
  }
  .verified {
    color: var(--good);
  }
  .missing {
    color: var(--bad);
  }
  .changed {
    color: var(--warn);
  }
  .unknown {
    color: var(--info);
  }
</style>
