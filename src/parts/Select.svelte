<script lang="ts" generics="V extends string | number | null">
  import Icon from './Icon.svelte'

  interface Choice {
    value: V
    label: string
    /** Heading above the choices that share it. */
    group?: string
  }
  interface Props {
    label: string
    value: V
    options: Choice[]
    /** Shows the label above the field. Otherwise it is only read aloud. */
    titled?: boolean
    small?: boolean
    onchoose: (value: V) => void
  }
  let { label, value, options, titled = false, small = false, onchoose }: Props = $props()
  const id = $props.id()
  const groups = $derived([...new Set(options.map((option) => option.group))])
</script>

<!-- Options carry their position, because their values can also be numbers or null. -->
<div class={{ titled, small }}>
  {#if titled}<label for={id}>{label}</label>{/if}
  <span>
    <select
      {id}
      aria-label={titled ? undefined : label}
      value={String(options.findIndex((option) => option.value === value))}
      onchange={(event) => onchoose(options[Number(event.currentTarget.value)]!.value)}
    >
      {#each groups as group (group)}
        {#snippet choices()}
          {#each options as option, i (i)}
            {#if option.group === group}<option value={String(i)}>{option.label}</option>{/if}
          {/each}
        {/snippet}
        {#if group}
          <optgroup label={group}>{@render choices()}</optgroup>
        {:else}
          {@render choices()}
        {/if}
      {/each}
    </select>
    <Icon name="down" size={13} />
  </span>
</div>

<style>
  .titled {
    display: grid;
    gap: 6px;
    margin: 17px 0;
  }
  label {
    font-size: 12px;
    color: var(--muted);
  }
  span {
    display: flex;
    align-items: center;
    position: relative;
    background: var(--raised);
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }
  select {
    appearance: none;
    width: 100%;
    min-height: 32px;
    padding: 7px 30px 7px 11px;
    border-radius: inherit;
    font-weight: 520;
    line-height: 1.3;
    cursor: pointer;
  }
  .titled select {
    min-height: 38px;
  }
  .small select {
    font-size: 12px;
    min-height: 29px;
    padding-block: 4px;
  }
  option {
    background: var(--raised);
    color: var(--text);
  }
  span :global(svg) {
    position: absolute;
    right: 9px;
    pointer-events: none;
  }
</style>
