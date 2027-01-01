<script lang="ts">
  import type { ArcadeSet, FileStatus } from '../lib/types'
  import { text } from '../lib/text'
  import Icon from './Icon.svelte'

  /** The file status of a game or file, as icon, colour and word. An arcade game whose files are
   *  fine is verified only when its content is the `set` of a list. */
  let {
    status,
    missingDisc = null,
    set = null,
  }: { status: FileStatus; missingDisc?: number | null; set?: ArcadeSet | null } = $props()

  const words = $derived(text.status.of(status, missingDisc, set))
  const unproven = $derived(status === 'verified' && (set === 'name' || set === 'none'))
</script>

<span
  class={unproven ? 'unproven' : status}
  title={status === 'verified' && set ? text.status.setText[set] : undefined}
>
  <Icon name={unproven ? 'check' : status} size={14} />
  {words}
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
  .unproven {
    color: var(--muted);
  }
  .unknown {
    color: var(--info);
  }
</style>
