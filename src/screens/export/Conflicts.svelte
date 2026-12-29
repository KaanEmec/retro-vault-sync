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
  const answerAll = (action: 'keep' | 'replace') =>
    task.answer(
      conflicts.map((conflict) => conflict.path),
      action,
    )
</script>

<Notice
  icon="warn"
  tone="warn"
  title={text.export.conflicts(conflicts.length)}
  text={text.export.conflictsText}
>
  {#if conflicts.length > 1}
    <div class="line">
      <Button kind="link" onclick={() => answerAll('keep')}>{text.export.keepAll}</Button>
      <Button kind="link" onclick={() => answerAll('replace')}>{text.export.replaceAll}</Button>
    </div>
  {/if}
  {#each conflicts.slice(0, shown) as { path, vaultBytes, destinationBytes, answer } (path)}
    <div class="conflict">
      <span class="mono">{path}</span>
      <small>{text.export.conflictSizes(vaultBytes, destinationBytes)}</small>
      <Select
        small
        label={path}
        value={answer}
        options={[
          { value: null, label: text.export.choose },
          { value: 'keep', label: text.export.keep },
          { value: 'replace', label: text.export.replace },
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
