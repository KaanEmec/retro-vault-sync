<script lang="ts">
  import { api } from '../lib/api'
  import { app } from '../lib/app.svelte'
  import { text } from '../lib/text'
  import type { ArcadeList } from '../lib/types'
  import Button from './Button.svelte'
  import Notice from './Notice.svelte'

  /** The person's list of arcade sets, where arcade games are part of an import or export. */
  let { list, onchange }: { list: ArcadeList; onchange?: () => void } = $props()
  const t = text.arcade

  async function set(path: string | null) {
    try {
      await api.chooseArcadeList(path)
      onchange?.()
    } catch (error) {
      app.fail(error)
    }
  }
  async function choose() {
    const path = await api.pickFile(t.choose, ['dat', 'xml']).catch(app.fail.bind(app))
    if (path) await set(path)
  }
</script>

<Notice
  icon="doc"
  tone={list.path && !list.readable ? 'warn' : 'plain'}
  title={!list.path ? t.none : list.readable ? t.title : t.unreadable}
  text={list.path && !list.readable ? t.unreadableText : t.text}
>
  {#if list.path}<p class="mono">{list.path}</p>{/if}
  <div class="line">
    <Button kind="link" onclick={choose}>{list.path ? t.other : t.choose}</Button>
    {#if list.path}<Button kind="link" onclick={() => set(null)}>{t.remove}</Button>{/if}
  </div>
</Notice>
