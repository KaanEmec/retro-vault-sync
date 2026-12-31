<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { markedMedia } from '../../lib/media'
  import { text } from '../../lib/text'
  import type { FileStatus, LibrarySummary } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Select from '../../parts/Select.svelte'
  import Tick from '../../parts/Tick.svelte'
  import { find } from '../find/words'
  import { list } from './list.svelte'

  /** A tag's own place needs no tag filter. */
  let { summary, tagShown }: { summary: LibrarySummary; tagShown: boolean } = $props()

  const statuses: FileStatus[] = ['missing', 'changed', 'unknown', 'verified']
  /** The kinds of picture that a lookup can find. */
  const findable = ['cover', 'screenshot'] as const
  const missing = $derived(findable.find((kind) => kind === list.filters.missingMedia))

  async function findMissing(kind: (typeof findable)[number]) {
    try {
      app.go({ name: 'find', games: await api.gameIds(list.query), scope: `filter:${kind}` })
    } catch (error) {
      app.fail(error)
    }
  }
</script>

<div>
  <Select
    small
    label={text.vault.status}
    value={list.filters.status}
    options={[
      { value: null, label: text.vault.allStatuses },
      ...statuses.map((value) => ({ value, label: text.status[value] })),
    ]}
    onchoose={(status) => list.narrow({ status })}
  />
  <Select
    small
    label={text.vault.region}
    value={list.filters.region}
    options={[
      { value: null, label: text.vault.allRegions },
      ...summary.regions.map((value) => ({ value, label: value })),
    ]}
    onchoose={(region) => list.narrow({ region })}
  />
  {#if tagShown}
    <Select
      small
      label={text.vault.tag}
      value={list.filters.tag}
      options={[
        { value: null, label: text.vault.allTags },
        ...summary.tags.map(({ id, name }) => ({ value: id, label: name })),
      ]}
      onchoose={(tag) => list.narrow({ tag })}
    />
  {/if}
  <Select
    small
    label={text.vault.media}
    value={list.filters.missingMedia}
    options={[
      { value: null, label: text.vault.allMedia },
      ...markedMedia.map((value) => ({ value, label: text.vault.missingMedia(value) })),
    ]}
    onchoose={(missingMedia) => list.narrow({ missingMedia })}
  />
  {#if missing && list.total}
    <Button kind="link" icon="search" onclick={() => findMissing(missing)}>
      {find.fromFilter(missing, list.total)}
    </Button>
  {/if}
  <Tick
    label={text.vault.edited}
    checked={list.filters.edited}
    ontick={(edited) => list.narrow({ edited })}
  />
  <Button kind="link" onclick={() => list.clear()}>{text.common.clear}</Button>
</div>

<style>
  div {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 10px;
  }
</style>
