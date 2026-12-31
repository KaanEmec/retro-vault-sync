<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import type { ApiError, Credit, Database, NewVersion } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Notice from '../../parts/Notice.svelte'
  import Version from '../../parts/Version.svelte'

  let { onclose }: { onclose: () => void } = $props()

  const words = text.settings
  const kinds = ['app', 'data', 'library'] as const
  let credits = $state.raw<Credit[]>([])
  api.credits().then(
    (list) => (credits = list),
    (error) => app.fail(error),
  )
  /** Every database in use, with its version (J25.5). */
  let databases = $state.raw<Database[]>([])
  api.databases().then(
    (list) => (databases = list),
    (error) => app.fail(error),
  )

  // Only the button asks GitHub. Nothing is downloaded.
  let checking = $state(false)
  let answer = $state.raw<NewVersion | null>(null)
  let failed = $state.raw<{ title: string; text?: string } | null>(null)

  async function check() {
    checking = true
    answer = failed = null
    try {
      answer = await api.checkNewVersion()
    } catch (error) {
      const { kind, message } = error as Partial<ApiError>
      failed =
        kind === 'refused' && message
          ? { title: message }
          : { title: words.offline, text: words.offlineText }
    } finally {
      checking = false
    }
  }
</script>

<Dialog title={text.common.app} {onclose}>
  <Version />
  <p>
    <Button icon="refresh" disabled={checking} onclick={check}>
      {checking ? words.checking : words.check}
    </Button>
  </p>
  {#if answer?.newer && answer.latest}
    <Notice
      icon="down"
      tone="good"
      role="status"
      title={words.newVersion(answer.latest)}
      text={words.newVersionText}
    >
      {#snippet action()}
        <Button
          kind="primary"
          icon="link"
          onclick={() => api.showNewVersion().catch((error) => app.fail(error))}
        >
          {words.openRelease}
        </Button>
      {/snippet}
    </Notice>
  {:else if answer}
    <Notice
      icon="verified"
      role="status"
      title={answer.latest ? words.upToDate : words.noRelease}
    />
  {:else if failed}
    <Notice icon="network" tone="warn" role="status" title={failed.title} text={failed.text} />
  {/if}
  <p>{words.licence}</p>
  {#each kinds as kind (kind)}
    {const list = $derived(credits.filter((credit) => credit.kind === kind))}
    {#if list.length}
      <h3>{words.credits[kind]}</h3>
      <ul aria-label={words.credits[kind]}>
        {#each list as credit, i (i)}
          <li>
            <b>{credit.name}</b> <small>{credit.licence}</small>
            {#if credit.url}<small class="url">{credit.url}</small>{/if}
          </li>
        {/each}
      </ul>
    {/if}
  {/each}
  <h3>{text.gameDatabase.inUse}</h3>
  {#if databases.length}
    <ul aria-label={text.gameDatabase.inUse}>
      {#each databases as database (database.id)}
        <li>
          <b>{database.name}</b>
          <small>{database.version} · {text.gameDatabase.licenceOf(database.licence)}</small>
          <small class="url">{database.credit}</small>
        </li>
      {/each}
    </ul>
  {:else}
    <p>{text.gameDatabase.noneInUse}</p>
  {/if}
  <p>{words.logs}</p>
  {#snippet actions()}
    <Button icon="doc" onclick={() => api.showLogs().catch((error) => app.fail(error))}>
      {words.showLogs}
    </Button>
  {/snippet}
</Dialog>

<style>
  h3 {
    margin-top: 18px;
  }
  ul {
    list-style: none;
    margin: 6px 0 14px;
    padding: 0;
  }
  li {
    padding: 6px 0;
    border-bottom: 1px solid var(--line);
  }
  .url {
    display: block;
    user-select: text;
  }
</style>
