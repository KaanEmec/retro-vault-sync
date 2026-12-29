<script lang="ts">
  import { text } from '../../lib/text'
  import Button from '../../parts/Button.svelte'
  import Notice from '../../parts/Notice.svelte'
  import TextField from '../../parts/TextField.svelte'
  import { task } from './task.svelte'

  /** Asks how the device names the chosen folder. Only the person can know it. */
  let { example }: { example: string } = $props()
  let path = $state('')
</script>

<Notice icon="sd" tone="warn" title={text.export.deviceRoot}>
  <form
    onsubmit={(event) => {
      event.preventDefault()
      if (path.trim()) task.setDeviceRoot(path.trim())
    }}
  >
    <TextField
      label={text.export.deviceRootText}
      hint={text.export.deviceRootExample(example)}
      bind:value={path}
    />
    <Button type="submit" disabled={!path.trim()}>{text.export.use}</Button>
  </form>
</Notice>

<style>
  form {
    color: var(--text);
  }
</style>
