<script lang="ts">
  import Icon from './Icon.svelte'

  /** `/` anywhere in the window focuses the first one of the screen. */
  let {
    label,
    value,
    onsearch,
  }: { label: string; value: string; onsearch: (text: string) => void } = $props()
</script>

<label>
  <Icon name="search" />
  <input
    type="search"
    aria-label={label}
    placeholder={label}
    {value}
    oninput={(event) => onsearch(event.currentTarget.value)}
  />
</label>

<style>
  label {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: 1;
    min-width: 129px;
    min-height: var(--control);
    padding: 5px 10px;
    background: var(--raised);
    border: 1px solid var(--field);
    border-radius: var(--radius);
    color: var(--muted);
  }
  /* The ring goes around the whole field, not the text inside it. */
  label:focus-within {
    border-color: var(--accent);
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  input {
    flex: 1;
    width: 100%;
    height: 20px;
    color: var(--text);
    outline: none;
  }
  input::placeholder {
    color: var(--muted);
    opacity: 1;
  }
  @media (pointer: coarse) {
    input {
      font-size: 16px;
    }
  }
</style>
