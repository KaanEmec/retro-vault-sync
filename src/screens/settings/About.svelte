<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import type { ApiError, NewVersion } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Notice from '../../parts/Notice.svelte'
  import Version from '../../parts/Version.svelte'
  import Logo from '../../shell/Logo.svelte'
  import Band from './Band.svelte'
  import Credits from './Credits.svelte'
  import Line from './Line.svelte'

  /** Settings › About & logs. */
  const words = text.settings
  let crediting = $state(false)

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

<div class="heading"><h3 tabindex="-1">{words.about}</h3></div>
<Band>
  <Logo plain />
  <div class="version"><Version /> · <span>{words.licence}</span></div>
</Band>
<section>
  <h4>{words.application}</h4>
  <Line icon="refresh" tone="mint" title={words.version} text={words.versionText}>
    {#snippet action()}
      <Button icon="refresh" disabled={checking} onclick={check}>
        {checking ? words.checking : words.check}
      </Button>
    {/snippet}
  </Line>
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
  <Line icon="doc" title={words.logs} text={words.logsText}>
    {#snippet action()}
      <Button icon="folder" onclick={() => api.showLogs().catch((error) => app.fail(error))}>
        {words.showLogs}
      </Button>
    {/snippet}
  </Line>
  <Line icon="shield" tone="violet" title={words.creditsTitle} text={words.creditsText}>
    {#snippet action()}
      <Button icon="next" onclick={() => (crediting = true)}>{words.viewCredits}</Button>
    {/snippet}
  </Line>
</section>
{#if crediting}<Credits onclose={() => (crediting = false)} />{/if}

<style>
  .version {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin-top: 9px;
    font-size: 12.5px;
    color: var(--muted);
  }
</style>
