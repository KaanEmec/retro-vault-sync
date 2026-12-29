<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import type { System } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Select from '../../parts/Select.svelte'
  import { list } from './list.svelte'

  let { gameIds, onclose }: { gameIds: number[]; onclose: () => void } = $props()
  let systems = $state.raw<System[]>([])
  let system = $state<string | null>(null)

  api.allSystems().then(
    (all) => (systems = all),
    (error) => {
      onclose()
      app.fail(error)
    },
  )

  function apply() {
    void list.change(api.changeSystem(gameIds, system!))
    onclose()
  }
</script>

<Dialog title={text.changeSystem.title(gameIds.length)} {onclose}>
  <p>{text.changeSystem.text}</p>
  <Select
    titled
    label={text.changeSystem.system}
    value={system}
    options={[
      { value: null, label: text.changeSystem.choose },
      ...systems.map(({ id, name }) => ({ value: id, label: name })),
    ]}
    onchoose={(id) => (system = id)}
  />
  {#snippet actions()}
    <Button kind="plain" onclick={onclose}>{text.common.cancel}</Button>
    <Button kind="primary" icon="check" disabled={!system} onclick={apply}>
      {text.changeSystem.apply}
    </Button>
  {/snippet}
</Dialog>
