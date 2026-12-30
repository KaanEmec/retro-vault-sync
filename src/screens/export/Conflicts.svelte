<script lang="ts">
  import { text } from '../../lib/text'
  import type { Conflict } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Notice from '../../parts/Notice.svelte'
  import Select from '../../parts/Select.svelte'
  import { task } from './task.svelte'

  /** Files of someone else, or of another game, at the destination. Each one is kept or replaced. */
  let { conflicts }: { conflicts: Conflict[] } = $props()

  const MORE = 20
  let shown = $state(MORE)
  const replaceable = $derived(conflicts.filter((conflict) => conflict.shown))
</script>

<Notice
  icon="warn"
  tone="warn"
  title={text.export.conflicts(conflicts.length)}
  text={text.export.conflictsText}
>
  {#if conflicts.length > 1}
    <div class="line">
      <Button kind="link" onclick={() => task.answer(conflicts, 'keep')}>
        {text.export.keepAll}
      </Button>
      {#if replaceable.length}
        <Button kind="link" onclick={() => task.answer(replaceable, 'replace')}>
          {text.export.replaceAll}
        </Button>
      {/if}
    </div>
  {/if}
  {#each conflicts.slice(0, shown) as conflict (conflict.path)}
    <div class="conflict">
      <span class="mono">{conflict.place}</span>
      <small>{conflict.reason}</small>
      {#if conflict.shown}
        <small>
          {text.export.conflictSizes(conflict.vaultBytes, conflict.destinationBytes)}
        </small>
      {/if}
      <Select
        small
        label={conflict.place}
        value={conflict.answer}
        options={[
          { value: null, label: text.export.choose },
          { value: 'keep', label: text.export.keep },
          ...(conflict.shown ? [{ value: 'replace' as const, label: text.export.replace }] : []),
        ]}
        onchoose={(action) => task.answer([conflict], action)}
      />
    </div>
  {/each}
  {#if conflicts.length > shown}
    <Button kind="link" onclick={() => (shown += MORE)}>{text.export.more}</Button>
  {/if}
</Notice>

<style>
  .conflict {
    display: grid;
    gap: 5px;
    margin-top: 10px;
    color: var(--text);
  }
</style>
