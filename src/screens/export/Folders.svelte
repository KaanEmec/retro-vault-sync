<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import type { ExportFolder } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import { task } from './task.svelte'

  /** The folder of each part, for a launcher that doesn't need everything in one place. */
  let { folders }: { folders: ExportFolder[] } = $props()

  async function change({ part }: ExportFolder) {
    try {
      const path = await api.pickFolder(text.export.pickPart(text.export.parts[part]))
      if (path) await task.chooseFolder(part, path)
    } catch (error) {
      app.fail(error)
    }
  }
</script>

<section class="part">
  <div class="kicker">{text.export.folders}</div>
  <small>{text.export.foldersText}</small>
  <ul>
    {#each folders as folder (folder.part)}
      {const { part, path, isApart, freeBytes, problem } = $derived(folder)}
      {const name = $derived(text.export.parts[part])}
      <li>
        <div class="between">
          <b>{name}</b>
          <span>
            <Button
              kind="link"
              aria-label={text.export.changeFolder(name)}
              onclick={() => change(folder)}
            >
              {text.export.changePart}
            </Button>
            {#if isApart}
              <Button
                kind="link"
                aria-label={text.export.resetFolder(name)}
                onclick={() => task.chooseFolder(part, null)}
              >
                {text.export.reset}
              </Button>
            {/if}
          </span>
        </div>
        {#if path}
          <span class="mono">{path}</span>
        {:else}
          <small>{text.export.keptElsewhere}</small>
        {/if}
        {#if problem}
          <small class="problem" role="status">
            {text.export.problems[problem]}. {problem === 'offline'
              ? text.export.folderAway
              : text.export.problemText[problem]}
          </small>
        {:else if freeBytes !== null}
          <small>{text.export.free(freeBytes)}</small>
        {/if}
      </li>
    {/each}
  </ul>
</section>

<style>
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li {
    display: grid;
    gap: 3px;
    padding: 10px 0;
    border-bottom: 1px solid var(--line);
  }
  .problem {
    color: var(--bad);
  }
</style>
