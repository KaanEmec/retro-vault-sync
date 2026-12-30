<script lang="ts">
  import { text } from '../../lib/text'
  import type { ImportGroup } from '../../lib/types'
  import Select from '../../parts/Select.svelte'
  import { wizard } from './wizard.svelte'

  /** The system of a folder: the suggestion first, then all systems, or Leave it out. */
  let { group, onchosen }: { group: ImportGroup; onchosen?: () => void } = $props()

  const choice = $derived(wizard.choices!.groups.find((one) => one.id === group.id))
  const nameOf = (id: string) => wizard.systems.find((system) => system.id === id)?.name ?? id
  const first = $derived(group.suggestion ?? choice?.system ?? null)
  /** An empty value is Leave it out. */
  const options = $derived([
    { value: null, label: text.import.chooseSystem },
    { value: '', label: text.import.leaveOut },
    ...(first ? [{ value: first, label: nameOf(first), group: text.import.suggested }] : []),
    ...wizard.systems
      .filter((system) => system.id !== first)
      .map(({ id, name }) => ({ value: id, label: name, group: text.import.allSystems })),
  ])
</script>

<Select
  label={text.import.systemOf(group.folder)}
  value={choice?.included === false ? '' : (choice?.system ?? null)}
  {options}
  onchoose={(system) => {
    void wizard.setSystem(group.id, system)
    onchosen?.()
  }}
/>
