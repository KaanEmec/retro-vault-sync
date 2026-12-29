<script lang="ts">
  import { app } from '../../lib/app.svelte'
  import { bytes, dateTime } from '../../lib/format'
  import { usesDiscs } from '../../lib/systems'
  import { text } from '../../lib/text'
  import type { GameDetails } from '../../lib/types'
  import Icon from '../../parts/Icon.svelte'
  import Status from '../../parts/Status.svelte'
  import Condition from '../system-files/Condition.svelte'
  import Disclosure from './Disclosure.svelte'

  let { game }: { game: GameDetails } = $props()

  const icon = $derived(usesDiscs(game.system) ? 'disc' : 'cart')
  const label = $derived.by(() => {
    const discs = (files: typeof game.files) => new Set(files.flatMap(({ disc }) => disc ?? []))
    const all = discs(game.files).size
    if (all < 2) return text.details.files
    const missing = discs(game.files.filter(({ status }) => status === 'missing')).size
    return `${text.details.files} · ${text.details.discs(all - missing, all)}`
  })
</script>

<div class="files">
  <Disclosure {icon} {label}>
    {#each game.files as file (file.path)}
      <div class="file">
        <Icon name={icon} />
        <div>
          <b>{file.name}</b>
          <span class="line">
            {#if file.bytes}<small>{bytes(file.bytes)}</small>{/if}
            <Status status={file.status} />
          </span>
          <small class="mono">{file.path}</small>
          <small>
            {file.checkedAt
              ? text.details.checked(dateTime(file.checkedAt))
              : text.details.notChecked}
          </small>
          {#if file.source}<small>{text.details.source} · {file.source}</small>{/if}
        </div>
      </div>
    {/each}
  </Disclosure>
</div>
{#if game.systemFiles.length}
  <div class="files">
    <Disclosure icon="chip" label={text.details.relatedFiles}>
      {#each game.systemFiles as file (file.id)}
        <button type="button" onclick={() => app.go({ name: 'system-files', file: file.id })}>
          <span class="name">
            <b>{file.name}</b>
            <small>{file.usedBy}</small>
          </span>
          <Condition condition={file.condition} />
        </button>
      {/each}
    </Disclosure>
  </div>
{/if}

<style>
  .files {
    border-top: 1px solid var(--line);
  }
  .file {
    display: flex;
    align-items: flex-start;
    gap: 9px;
    font-size: 12px;
    line-height: 1.45;
  }
  .file + .file {
    margin-top: 12px;
  }
  .file > :global(svg) {
    margin-top: 2px;
    color: var(--muted);
  }
  b {
    font-weight: 520;
  }
  small {
    display: block;
    margin-top: 3px;
    font-size: 11px;
  }
  .line {
    gap: 0 9px;
  }
  .line :global(span) {
    margin-top: 3px;
    font-size: 11px;
  }
  button {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px 9px;
    width: calc(100% + 12px);
    margin-inline: -6px;
    padding: 6px;
    font-size: 12px;
    text-align: left;
  }
  .name {
    flex: 1;
    min-width: 105px;
  }
</style>
