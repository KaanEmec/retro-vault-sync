<script lang="ts">
  import { untrack } from 'svelte'
  import { api } from '../../lib/api'
  import { app, type Place } from '../../lib/app.svelte'
  import type { IconName } from '../../lib/icons'
  import { text } from '../../lib/text'
  import type {
    CheckResult,
    SystemFileCondition,
    SystemFileGroup,
    SystemFileRow,
  } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import CheckFiles from '../../parts/CheckFiles.svelte'
  import Locate from '../../parts/Locate.svelte'
  import Notice from '../../parts/Notice.svelte'
  import Row from '../../parts/Row.svelte'
  import Select from '../../parts/Select.svelte'
  import Condition from './Condition.svelte'
  import FileDetails from './FileDetails.svelte'

  let { place }: { place: Extract<Place, { name: 'system-files' }> } = $props()

  const groups: SystemFileGroup[] = ['bios', 'firmware', 'support', 'settings']
  const icons: Record<SystemFileGroup, IconName> = {
    bios: 'chip',
    firmware: 'stack',
    support: 'folder',
    settings: 'settings',
  }

  let files = $state.raw<SystemFileRow[] | null>(null)
  let system = $state<string | null>(null)
  let group = $state<SystemFileGroup | null>(null)
  let condition = $state<SystemFileCondition | null>(null)
  let chosen = $state<string | null>(null)
  let checked = $state.raw<CheckResult | null>(null)
  /** `'folder'` searches a folder for everything that is missing. */
  let locating = $state<SystemFileRow | 'folder' | null>(null)

  $effect(() => {
    system = place.system ?? null
    group = condition = null
    chosen = place.file ?? null
  })

  $effect(() => {
    // The summary is new after every change of the library.
    void app.summary
    void place.exportTarget
    untrack(() => void load())
  })
  const load = (): Promise<unknown> =>
    api.systemFiles(place.exportTarget).then(
      (all) => (files = all),
      (error) => app.fail(error, load),
    )

  const systems = $derived(
    [...new Set((files ?? []).flatMap((file) => file.systems))]
      .concat(system ?? [])
      .filter((id, i, all) => all.indexOf(id) === i)
      .map((id) => ({ value: id, label: app.systemName(id) }))
      .sort((a, b) => a.label.localeCompare(b.label)),
  )
  const shown = $derived(
    (files ?? []).filter(
      (file) =>
        (system === null || file.systems.includes(system)) &&
        (group === null || file.group === group) &&
        (condition === null || file.condition === condition),
    ),
  )
  const focused = $derived(shown.find((file) => file.id === chosen) ?? shown[0])

  /** What a file belongs to is often no more than its systems. */
  function subtitle(file: SystemFileRow): string {
    const names = file.systems.map((id) => app.systemName(id)).join(', ')
    return [...new Set([names, file.usedBy])].filter(Boolean).join(' · ')
  }
  function reset() {
    system = group = condition = null
  }
</script>

<div class="page">
  <div class="heading">
    <div>
      <h2>{text.systemFiles.title}</h2>
      <p>{text.systemFiles.intro}</p>
    </div>
    <div class="line">
      {#if place.exportTarget}
        <Button kind="plain" icon="prev" onclick={() => app.back()}>
          {text.systemFiles.backToExport}
        </Button>
      {/if}
      <Button icon="folder" onclick={() => (locating = 'folder')}>{text.locate.lookThrough}</Button>
      <CheckFiles ondone={(result) => (checked = result)} />
    </div>
  </div>

  <div class="line filters">
    <Select
      label={text.systemFiles.system}
      value={system}
      options={[{ value: null, label: text.shell.allSystems }, ...systems]}
      onchoose={(value) => (system = value)}
    />
    <Select
      label={text.systemFiles.kind}
      value={group}
      options={[
        { value: null, label: text.systemFiles.allKinds },
        ...groups.map((value) => ({ value, label: text.systemFiles.groups[value] })),
      ]}
      onchoose={(value) => (group = value)}
    />
    <Select
      label={text.systemFiles.condition}
      value={condition}
      options={[
        { value: null, label: text.systemFiles.allConditions },
        ...Object.entries(text.conditions).map(([value, label]) => ({
          value: value as SystemFileCondition,
          label,
        })),
      ]}
      onchoose={(value) => (condition = value)}
    />
    <small aria-live="polite">{text.systemFiles.entries(shown.length)}</small>
  </div>

  {#if checked}
    <Notice
      icon={checked.unchecked ? 'warn' : 'verified'}
      tone={checked.unchecked ? 'warn' : 'good'}
      role="status"
      title={checked.unchecked ? text.check.incomplete : text.check.complete}
      text={text.check.result(checked)}
    />
  {/if}

  {#if files}
    <div class={['split', { browse: !!focused }]}>
      <div>
        {#each groups as name (name)}
          {const own = $derived(shown.filter((file) => file.group === name))}
          {#if own.length}
            <section class="part" aria-label={text.systemFiles.groups[name]}>
              <h3 class="kicker">{text.systemFiles.groups[name]}</h3>
              {#each own as file (file.id)}
                <Row
                  icon={icons[name]}
                  title={file.name}
                  text={subtitle(file)}
                  chosen={file.id === focused?.id}
                  onclick={() => (chosen = file.id)}
                >
                  {#snippet end()}<Condition condition={file.condition} />{/snippet}
                </Row>
              {/each}
            </section>
          {/if}
        {/each}
        {#if !files.length}
          <Notice icon="chip" title={text.systemFiles.none} text={text.systemFiles.noneText} />
        {:else if !shown.length}
          <Notice icon="search" title={text.systemFiles.noMatch} text={text.systemFiles.tryOther}>
            {#snippet action()}
              <Button kind="link" onclick={reset}>{text.systemFiles.clear}</Button>
            {/snippet}
          </Notice>
        {/if}
      </div>
      {#if focused}
        {#key focused.id}
          <FileDetails
            file={focused}
            exportTarget={place.exportTarget}
            onlocate={() => (locating = focused!)}
          />
        {/key}
      {/if}
    </div>
  {/if}
</div>

{#if locating}
  <Locate
    target={locating === 'folder' ? undefined : { kind: 'system_file', id: locating.id }}
    exportTarget={place.exportTarget}
    onclose={() => (locating = null)}
  />
{/if}

<style>
  .filters {
    margin-bottom: 14px;
  }
  .filters > :global(div) {
    flex: 1 1 145px;
    max-width: 260px;
  }
</style>
