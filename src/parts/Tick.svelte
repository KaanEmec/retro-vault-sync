<script lang="ts">
  interface Props {
    /** Read aloud, and shown beside the box unless `bare`. */
    label: string
    /** Grey text behind the label. */
    note?: string
    checked: boolean
    /** Some, but not all, of a group. */
    partly?: boolean
    bare?: boolean
    disabled?: boolean
    tabindex?: number
    /** `range` is true while Shift is held. */
    ontick: (checked: boolean, range: boolean) => void
  }
  let {
    label,
    note,
    checked,
    partly = false,
    bare = false,
    disabled,
    tabindex,
    ontick,
  }: Props = $props()
</script>

{#snippet box()}
  <input
    type="checkbox"
    aria-label={bare ? label : undefined}
    {checked}
    indeterminate={partly}
    {disabled}
    {tabindex}
    onclick={(event) => {
      event.stopPropagation()
      const input = event.currentTarget
      ontick(input.checked, event.shiftKey)
      // The parent decides. Without this the box could disagree with it.
      input.checked = checked
    }}
  />
{/snippet}

{#if bare}
  {@render box()}
{:else}
  <label>
    {@render box()}<span>
      {label}{#if note}{' '}<small>{note}</small>{/if}
    </span>
  </label>
{/if}

<style>
  label {
    display: inline-flex;
    align-items: center;
    gap: 9px;
    cursor: pointer;
  }
</style>
