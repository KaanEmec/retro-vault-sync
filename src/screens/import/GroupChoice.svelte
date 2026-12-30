<script lang="ts">
  import { app } from '../../lib/app.svelte'
  import { bytes } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { ImportGroup, ImportGroupChoice, System } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Select from '../../parts/Select.svelte'
  import Tick from '../../parts/Tick.svelte'

  /** One folder of the source: whether it comes along, and as which system. */
  interface Props {
    group: ImportGroup
    choice: ImportGroupChoice
    /** The app couldn't tell the system when it scanned. The question stays after the answer. */
    asked: boolean
    /** Best guess for a question. */
    suggestion: string | null
    systems: System[]
    onchange: (choice: ImportGroupChoice) => void
  }
  let { group, choice, asked, suggestion, systems, onchange }: Props = $props()

  let correcting = $state(false)
  const systemName = (id: string) =>
    systems.find((system) => system.id === id)?.name ?? app.systemName(id)

  const open = $derived(choice.included && choice.system === null)
  const name = $derived(asked || !choice.system ? group.folder : systemName(choice.system))
  const facts = $derived(
    [
      name !== group.folder && group.folder,
      // The size isn't known before the question is answered.
      group.bytes > 0 && bytes(group.bytes),
      group.existingGames > 0 && text.import.here(group.existingGames),
    ].filter(Boolean),
  )
  /** An empty value is Leave out. */
  const options = $derived([
    { value: null, label: text.import.chooseSystem },
    { value: '', label: text.import.leaveOut },
    ...(suggestion
      ? [{ value: suggestion, label: systemName(suggestion), group: text.import.suggested }]
      : []),
    ...systems
      .filter((system) => system.id !== suggestion)
      .map(({ id, name }) => ({ value: id, label: name, group: text.import.allSystems })),
  ])
  function choose(system: string | null) {
    onchange({ ...choice, included: system !== '', system: system || null })
  }
</script>

<div class={['group', { open }]}>
  <div class="between">
    <Tick
      label={text.import.group(name, group.games)}
      checked={choice.included}
      ontick={(included) => onchange({ ...choice, included })}
    />
    {#if !asked}
      <Button
        kind="link"
        aria-label={text.import.changeSystemOf(group.folder)}
        aria-expanded={correcting}
        onclick={() => (correcting = !correcting)}
      >
        {text.import.changeSystem}
      </Button>
    {/if}
  </div>
  <small>{facts.join(' · ')}</small>
  {#if asked || correcting}
    {#if group.examples.length}<p>{group.examples.join(', ')}</p>{/if}
    {#if group.reason}<p class="muted">{text.import.foundBy(group.reason)}</p>{/if}
    <div class="line">
      <Select
        label={text.import.systemOf(group.folder)}
        value={choice.included ? choice.system : ''}
        {options}
        onchoose={choose}
      />
      {#if open && suggestion}
        <Button icon="check" onclick={() => choose(suggestion)}>
          {text.import.use(systemName(suggestion))}
        </Button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .group {
    padding-block: 9px;
    border-bottom: 1px solid var(--line);
  }
  .group :global(label) {
    font-weight: 570;
  }
  small {
    display: block;
    margin: 3px 0 0 23px;
  }
  p {
    margin: 9px 0 0;
  }
  .line {
    margin-top: 9px;
  }
  .open {
    padding: 13px 14px;
    border: 1px solid color-mix(in srgb, var(--accent) 42%, transparent);
    border-radius: 9px;
    background: var(--tint);
  }
</style>
