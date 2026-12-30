<script lang="ts">
  import type { IconName } from '../../lib/icons'
  import Button from '../../parts/Button.svelte'
  import Notice from '../../parts/Notice.svelte'
  import TextField from '../../parts/TextField.svelte'

  /** Asks for something only the person can know, such as how the device names the folder. */
  let {
    icon,
    title,
    label,
    hint,
    button,
    answer,
  }: {
    icon: IconName
    title: string
    label: string
    hint: string
    button: string
    answer: (value: string) => void
  } = $props()
  let value = $state('')
</script>

<Notice {icon} tone="warn" {title}>
  <form
    onsubmit={(event) => {
      event.preventDefault()
      if (value.trim()) answer(value.trim())
    }}
  >
    <TextField {label} {hint} bind:value />
    <Button type="submit" disabled={!value.trim()}>{button}</Button>
  </form>
</Notice>

<style>
  form {
    color: var(--text);
  }
</style>
