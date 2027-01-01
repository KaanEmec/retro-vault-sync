<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements'

  interface Props extends Omit<HTMLInputAttributes, 'value'> {
    label: string
    value: string
    /** Under the field, such as the original value. */
    hint?: string
    error?: string
  }
  let { label, value = $bindable(), hint, error, ...rest }: Props = $props()
  const id = $props.id()
</script>

<div class="field">
  <label for={id}>{label}</label>
  <input
    {id}
    type="text"
    bind:value
    aria-invalid={error ? true : undefined}
    aria-describedby={hint || error ? `${id}-hint` : undefined}
    {...rest}
  />
  {#if hint || error}
    <small id="{id}-hint" class={{ error }}>{error ?? hint}</small>
  {/if}
</div>

<style>
  .field {
    display: grid;
    gap: 6px;
    margin: 17px 0;
  }
  label {
    font-size: 12px;
    color: var(--muted);
  }
  input {
    width: 100%;
    min-height: var(--control);
    padding: 5px 10px;
    background: var(--bg);
    border: 1px solid var(--field);
    border-radius: var(--radius);
  }
  .error {
    color: var(--bad);
  }
</style>
