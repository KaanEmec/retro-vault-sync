<script lang="ts">
  import { tick } from 'svelte'
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { dateTime } from '../../lib/format'
  import { text } from '../../lib/text'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Notice from '../../parts/Notice.svelte'
  import Row from '../../parts/Row.svelte'
  import { task } from './task.svelte'

  /** Forget, "Is this the card?" and "Where is it now?" for the chosen remembered destination. */
  const words = text.remembered
  const one = $derived(task.chosenRemembered)
  const card = $derived(one ? task.placeName(one.path) : '')
  /** The place that holds it now, in "Where is it now?". */
  let there = $state<string | null>(null)
  /** Places that no remembered destination has. */
  const free = $derived(
    task.drives.filter(
      (drive) => drive.online && !task.remembered?.some((other) => other.path === drive.path),
    ),
  )
  $effect(() => {
    if (task.dialog !== 'move') there = null
  })
  const close = () => {
    task.dialog = null
    there = null
  }

  async function forget() {
    await task.forget()
    await tick()
    // The first remembered one, or else the first location.
    document.querySelector<HTMLElement>('main .split button[aria-pressed]')?.focus()
  }

  async function pickFolder() {
    try {
      there = (await api.pickFolder(text.export.folder)) ?? there
    } catch (error) {
      app.fail(error)
    }
  }
</script>

{#if one && task.dialog === 'forget'}
  <Dialog closeFirst title={words.forgetTitle(one.name)} onclose={close}>
    <p>{words.forgetText(one.name)}</p>
    <Notice icon="shield" tone="good" title={words.nothingChanges(card)} text={words.staysText} />
    <p>{words.forgetLater(card)}</p>
    {#snippet actions()}
      <Button kind="primary" icon="remove" onclick={forget}>{words.forgetYes(one.name)}</Button>
    {/snippet}
  </Dialog>
{:else if one && task.dialog === 'card'}
  <Dialog closeFirst title={words.cardTitle(one.name)} onclose={close}>
    <p>{words.cardText(card, one.name, dateTime(one.exportedAt))}</p>
    <section class="part">
      <div class="kicker">{words.whyTitle}</div>
      <ul>
        <li>{words.whyOlder(one.name)}</li>
        <li>{words.whyNewer(one.name)}</li>
      </ul>
    </section>
    <Row
      icon="check"
      title={words.isCard}
      text={words.isCardText(one.name, card)}
      onclick={() => task.moveHere(one.path)}
    />
    <Row icon="dash" title={words.notNow} text={words.notNowText} onclick={close} />
  </Dialog>
{:else if one && task.dialog === 'twin'}
  <Dialog closeFirst title={words.cardTitle(one.name)} onclose={close}>
    {const isElsewhere = $derived(task.twin !== one.path)}
    <p>{words.twinText(task.placeName(task.twin), one.name, isElsewhere ? one.path : null)}</p>
    <section class="part">
      <div class="kicker">{words.whyTitle}</div>
      <ul>
        <li>{words.twinSame}</li>
        <li>{words.twinCopy}</li>
      </ul>
    </section>
    <Row
      icon="check"
      title={words.isCard}
      text={words.isCardText(one.name, task.placeName(task.twin))}
      onclick={() => task.moveHere(task.twin)}
    />
    <!-- One place is one remembered destination, so a copy at the card's own place can't be
         another one. -->
    {#if isElsewhere}
      <Row
        icon="sd"
        title={words.isCopy}
        text={words.isCopyText(one.name)}
        onclick={() => task.exportToCopy()}
      />
    {/if}
    <Row icon="dash" title={words.notNow} text={words.twinNotNow} onclick={close} />
  </Dialog>
{:else if one && task.dialog === 'move'}
  <Dialog closeFirst title={words.whereTitle(one.name)} onclose={close}>
    <p>{words.whereText(one.name)}</p>
    {#each free as drive (drive.path)}
      <Row
        icon={drive.kind === 'card' ? 'sd' : drive.kind}
        title={text.export.drives[drive.kind]}
        text={drive.name}
        chosen={there === drive.path}
        onclick={() => (there = drive.path)}
      />
    {/each}
    <Row
      icon="folder"
      title={text.export.folder}
      text={there && !free.some((drive) => drive.path === there) ? there : text.export.folderText}
      chosen={Boolean(there && !free.some((drive) => drive.path === there))}
      onclick={pickFolder}
    />
    <p><small>{words.onlyFree}</small></p>
    {#if there}
      <Notice
        icon="shield"
        title={words.whatChanges}
        text={words.whatChangesText(one.name, there)}
      />
    {/if}
    {#snippet actions()}
      <Button
        kind="primary"
        icon="check"
        disabled={!there}
        onclick={() => there && task.moveHere(there)}
      >
        {words.isCard}
      </Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  ul {
    margin: 6px 0 0;
    padding-left: 17px;
    color: var(--muted);
  }
</style>
