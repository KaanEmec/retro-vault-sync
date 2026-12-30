<script lang="ts">
  import { text } from '../../lib/text'
  import type { Conflict } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Notice from '../../parts/Notice.svelte'
  import Select from '../../parts/Select.svelte'
  import { task } from './task.svelte'

  /** Files that someone else put at the destination. Each one is kept or replaced. */
  let { conflicts }: { conflicts: Conflict[] } = $props()

  const MORE = 20
  let shown = $state(MORE)
  const paths = (some: Conflict[]) => some.map((conflict) => conflict.path)
  const replaceable = $derived(conflicts.filter((conflict) => !conflict.blocked))
</script>

<Notice
  icon="warn"
  tone="warn"
  title={text.export.conflicts(conflicts.length)}
  text={text.export.conflictsText}
>
  {#if conflicts.length > 1}
    <div class="line">
      <Button kind="link" onclick={() => task.answer(paths(conflicts), 'keep')}>
        {text.export.keepAll}
      </Button>
      {#if replaceable.length}
        <Button kind="link" onclick={() => task.answer(paths(replaceable), 'replace')}>
          {text.export.replaceAll}
        </Button>
      {/if}
    </div>
  {/if}
  {#each conflicts.slice(0, shown) as { path, vaultBytes, destinationBytes, blocked, answer } (path)}
    <div class="conflict">
      <span class="mono">{path}</span>
      <small>{blocked ?? text.export.conflictSizes(vaultBytes, destinationBytes)}</small>
      <Select
        small
        label={path}
        value={answer}
        options={[
          { value: null, label: text.export.choose },
          { value: 'keep', label: text.export.keep },
          ...(blocked ? [] : [{ value: 'replace' as const, label: text.export.replace }]),
        ]}
        onchoose={(action) => task.answer([path], action)}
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
