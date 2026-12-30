<script lang="ts">
  import { tick } from 'svelte'
  import { text } from '../../lib/text'
  import type { ImportGroup } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Line from './Line.svelte'
  import SystemSelect from './SystemSelect.svelte'
  import { wizard } from './wizard.svelte'

  /** Which system is a folder the app couldn't tell? It is answered before the copy. */
  let { group }: { group: ImportGroup } = $props()

  const choice = $derived(wizard.choices!.groups.find((one) => one.id === group.id))
  const open = $derived(choice?.included !== false && !choice?.system)
  const suggested = $derived(
    wizard.systems.find((system) => system.id === group.suggestion)?.name ?? group.suggestion,
  )

  /** The button goes with the question, so the focus goes to the answer. */
  async function use(event: MouseEvent, system: string) {
    const row = (event.currentTarget as Element).closest('.line-row')
    void wizard.setSystem(group.id, system)
    await tick()
    row?.querySelector('select')?.focus()
  }
</script>

<Line
  icon={open ? 'unknown' : 'folder'}
  tone={open ? 'warn' : undefined}
  title={text.import.folderQuestion(group.folder)}
  text={text.import.folderExamples(group.games, ...group.examples)}
>
  {#if group.reason}<small>{text.import.foundBy(group.reason)}</small>{/if}
  {#snippet end()}
    {#if open && group.suggestion}
      <Button icon="check" onclick={(event) => use(event, group.suggestion!)}>
        {text.import.use(suggested!)}
      </Button>
    {/if}
    <SystemSelect {group} />
  {/snippet}
</Line>
