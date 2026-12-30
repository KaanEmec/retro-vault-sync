<script lang="ts">
  import { onMount, tick } from 'svelte'
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import type { ImportGroup, System } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Select from '../../parts/Select.svelte'
  import Line from './Line.svelte'
  import { wizard } from './wizard.svelte'

  /** Which system is a folder the app couldn't tell? It is answered before the copy. */
  let { group }: { group: ImportGroup } = $props()

  let systems = $state.raw<System[]>([])
  onMount(async () => {
    try {
      systems = await api.allSystems()
    } catch (error) {
      app.fail(error)
    }
  })

  const choice = $derived(wizard.choices!.groups.find((one) => one.id === group.id))
  const open = $derived(choice?.included !== false && !choice?.system)
  const nameOf = (id: string) => systems.find((system) => system.id === id)?.name ?? id
  /** An empty value is Leave it out. */
  const options = $derived([
    { value: null, label: text.import.chooseSystem },
    { value: '', label: text.import.leaveOut },
    ...(group.suggestion
      ? [{ value: group.suggestion, label: nameOf(group.suggestion), group: text.import.suggested }]
      : []),
    ...systems
      .filter((system) => system.id !== group.suggestion)
      .map(({ id, name }) => ({ value: id, label: name, group: text.import.allSystems })),
  ])

  /** The button goes with the question, so the focus goes to the answer. */
  async function use(event: MouseEvent, system: string) {
    const row = (event.currentTarget as Element).closest('.line-row')
    answer(system)
    await tick()
    row?.querySelector('select')?.focus()
  }

  function answer(system: string | null) {
    const groups = wizard.choices!.groups.map((one) =>
      one.id === group.id ? { ...one, included: system !== '', system: system || null } : one,
    )
    void wizard.update({ groups })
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
        {text.import.use(nameOf(group.suggestion))}
      </Button>
    {/if}
    <Select
      label={text.import.systemOf(group.folder)}
      value={choice?.included === false ? '' : (choice?.system ?? null)}
      {options}
      onchoose={answer}
    />
  {/snippet}
</Line>
