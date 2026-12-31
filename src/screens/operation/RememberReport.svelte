<script lang="ts">
  import { tick } from 'svelte'
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { folderName } from '../../lib/format'
  import { errorText, text } from '../../lib/text'
  import type { ExportTarget, Remembered, Report } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Info from '../../parts/Info.svelte'
  import Notice from '../../parts/Notice.svelte'
  import TextField from '../../parts/TextField.svelte'
  import { isPartial } from './headline'

  /** The report of a finished export offers to remember its destination, or says what it is. */
  let { report }: { report: Report } = $props()
  const request = $derived(report.request!)
  const words = text.remembered

  let remembered = $state.raw<Remembered[] | null>(null)
  let targets = $state.raw<ExportTarget[]>([])
  let name = $state('')
  let problem = $state<string | null>(null)
  let said = $state<string | null>(null)
  let busy = $state(false)
  let status = $state<HTMLElement | null>(null)

  async function load() {
    try {
      ;[remembered, targets] = await Promise.all([
        api.rememberedDestinations(),
        api.exportTargets(),
      ])
    } catch (error) {
      app.fail(error)
    }
  }
  $effect(() => {
    // The card's name to start with.
    name = folderName(report.root)
    void load()
  })

  const productOf = (id: string) => targets.find((target) => target.id === id)
  const appName = $derived(productOf(request.targetId)?.productName ?? '')
  const updated = $derived(remembered?.find((one) => one.id === report.updated))
  const here = $derived(remembered?.find((one) => one.path === report.root))
  const sameApp = $derived(
    here?.apps.some((id) => productOf(id)?.product === productOf(request.targetId)?.product),
  )
  const card = $derived(folderName(report.root))
  const choice = $derived(
    words.choice(
      request.scope.systems.map((id) => app.systemName(id)).join(', '),
      request.scope.added.length,
    ),
  )

  /** Runs an answer, then shows the destination as it is now. */
  async function answer(work: () => Promise<unknown>, done: string) {
    busy = true
    problem = null
    try {
      await work()
      await load()
      said = done
      await tick()
      status?.querySelector('button')?.focus()
    } catch (error) {
      problem = errorText(error).text
    }
    busy = false
  }

  const showInExport = () => app.go({ name: 'export' })
</script>

{#snippet inExport()}
  <Button kind="link" onclick={showInExport}>{words.showInExport}</Button>
{/snippet}

{#if remembered}
  <!-- There before its text, so that screen readers say the text when it comes. -->
  <div bind:this={status} aria-live="polite">
    {#if said}
      <Notice icon="verified" tone="good" title={said} action={inExport} />
    {/if}
  </div>
  {#if said}
    <!-- Said above. -->
  {:else if updated}
    <!-- Something waits after a file that failed, or after changes since. -->
    {const counts = $derived(words.counts(updated.waiting))}
    {#if !counts && isPartial(report)}
      <Notice
        icon="warn"
        tone="warn"
        title={words.notAllThere(updated.name)}
        text={words.notAllThereText}
      />
    {:else}
      <Notice
        icon={counts ? 'changed' : 'verified'}
        tone={counts ? 'warn' : 'good'}
        title={counts ? words.waitsNow(updated.name, counts) : words.upToDateNow(updated.name)}
        text={words.showsWaiting}
      />
    {/if}
  {:else if here?.card === 'other_mark' && sameApp}
    <Notice
      icon="sd"
      tone="warn"
      title={words.cardTitle(here.name)}
      text={words.noMarkReportText(card, here.name)}
    >
      {#snippet action()}
        <Button
          icon="check"
          disabled={busy}
          onclick={() =>
            answer(
              () => api.moveDestinationToExport(here.id, report.operation.id),
              words.fromNow(here.name, card),
            )}
        >
          {words.isCard}
        </Button>
      {/snippet}
    </Notice>
  {:else if here && !sameApp}
    {const apps = $derived(here.apps.map((id) => productOf(id)?.productName ?? id).join(' + '))}
    <Notice icon="stack" title={words.here(card, here.name)} text={words.addAppText(appName, apps)}>
      {#snippet action()}
        <Button
          icon="plus"
          disabled={busy}
          onclick={() =>
            answer(
              () => api.addDestinationApp(here.id, report.operation.id),
              words.appAdded(appName, here.name),
            )}
        >
          {words.addApp(appName)}
        </Button>
      {/snippet}
    </Notice>
  {:else if here}
    <Notice
      icon="verified"
      tone="good"
      title={words.rememberedAs(here.name)}
      text={words.showsWaiting}
      action={inExport}
    />
  {:else}
    <section class="part">
      <div class="kicker">{words.rememberTitle}</div>
      <p>{words.rememberText}</p>
      <TextField label={words.name} bind:value={name} maxlength={40} />
      <Info name={words.app} value={appName} />
      <Info name={words.nextTime} value={choice} />
      <p><small>{words.followNew}</small></p>
      <div class="actions">
        <Button
          icon="check"
          disabled={busy || !name.trim()}
          onclick={() =>
            answer(
              () => api.rememberDestination(report.operation.id, name),
              words.rememberedAs(name.trim()),
            )}
        >
          {words.remember}
        </Button>
      </div>
    </section>
  {/if}
  {#if problem}<Notice icon="warn" tone="warn" role="alert" title={problem} />{/if}
{/if}
