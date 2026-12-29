<script lang="ts">
  import { text } from '../../lib/text'
  import type { FileStatus, LibrarySummary, MediaType } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Select from '../../parts/Select.svelte'
  import Tick from '../../parts/Tick.svelte'
  import { list } from './list.svelte'

  /** A tag's own place needs no tag filter. */
  let { summary, tagShown }: { summary: LibrarySummary; tagShown: boolean } = $props()

  const statuses: FileStatus[] = ['missing', 'changed', 'unknown', 'verified']
  /** The five kinds of the wide grid. */
  const media: MediaType[] = ['cover', 'physical_media', 'screenshot', 'video', 'manual']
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
      ...media.map((value) => ({ value, label: text.vault.missingMedia(value) })),
    ]}
    onchoose={(missingMedia) => list.narrow({ missingMedia })}
  />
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
