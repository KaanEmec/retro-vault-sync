import { fireEvent, screen, waitFor, within } from '@testing-library/svelte'
import type { Api } from '../../lib/api'
import type { World } from '../../lib/mock'
import { app } from '../../lib/app.svelte'
import { openApp } from '../../open-app'
import type { ImportChoices, ImportRoute, KindPlan } from '../../lib/types'
import { wizard } from './wizard.svelte'

type Opened = Awaited<ReturnType<typeof openApp>>

const heading = (name: string | RegExp) => screen.findByRole('heading', { name })
const button = (name: string | RegExp) => screen.getByRole('button', { name })
const track = (name: string) => screen.getByRole('radiogroup', { name })
const stop = (row: string, rule: string) => within(track(row)).getByRole('radio', { name: rule })
const chosen = (row: string) =>
  within(track(row))
    .queryAllByRole('radio', { checked: true })
    .map((one) => one.getAttribute('aria-label'))
    .join()
const planned = (row: string) => track(row).closest('.row')!.querySelector('.count')!.textContent
const settled = () => waitFor(() => expect(wizard.waiting).toBe(false))
const kind = (name: KindPlan['kind']) => wizard.plan!.kinds.find((one) => one.kind === name)!

/** Reads the large card and opens its rules. */
async function rules(
  route: ImportRoute = 'everything',
  arrange?: (world: World, api: Api) => void,
): Promise<Opened & { plans: () => number }> {
  let plans = 0
  const opened = await openApp({
    arrange(world, api) {
      arrange?.(world, api)
      const { planImport } = api
      api.planImport = (...given) => {
        plans++
        return planImport(...given)
      }
    },
  })
  app.go({ name: 'import', path: '/Volumes/BIG CARD' })
  await heading('What do you want from BIG CARD?')
  if (route === 'media') {
    await opened.user.click(screen.getByRole('radio', { name: /^Media and details/ }))
    await settled()
    // The page is always one of its steps.
    await opened.user.click(button('Continue'))
    await heading('Are these the same games?')
    await opened.user.click(button('Continue'))
  } else await opened.user.click(button('Edit rules'))
  await heading('Import rules')
  plans = 0
  return { ...opened, plans: () => plans }
}

/** 500 px wide, so that each of the five stops of a media row has 100. */
function measure() {
  const box = { left: 0, right: 500, width: 500, top: 0, bottom: 40, height: 40, x: 0, y: 0 }
  vi.spyOn(Element.prototype, 'getBoundingClientRect').mockReturnValue(box as DOMRect)
  Element.prototype.setPointerCapture = () => {}
}
const at = (x: number) => ({ pointerId: 1, button: 0, clientX: x, clientY: 10 })
async function press(row: string, x: number) {
  const target = track(row).children[Math.floor(x / 100)]!
  await fireEvent.pointerDown(target, at(x))
}
const move = (x: number) => fireEvent.pointerMove(window, at(x))
const release = (x: number) => fireEvent.pointerUp(window, at(x))
/** The browser sends a click to what was captured, and a real one has a detail. */
const click = (target: Element) => fireEvent.click(target, { detail: 1 })

afterEach(() => vi.restoreAllMocks())

describe('tracks', () => {
  test('a click picks a stop, and only the kind in that row changes', async () => {
    const { user, plans } = await rules()
    const before = planned('Cover')
    expect(chosen('Cover')).toBe('Fill gaps')
    await user.click(stop('Cover', 'Skip'))
    await settled()
    expect([chosen('Cover'), planned('Cover')]).toEqual(['Skip', '—'])
    expect(chosen('Screenshot')).toBe('Fill gaps')
    expect(plans()).toBe(1)
    await user.click(stop('Cover', 'Skip'))
    expect(plans()).toBe(1)
    await user.click(stop('Cover', 'Fill gaps'))
    await settled()
    expect(planned('Cover')).toBe(before)
  })

  test('arrows, Home and End move along, and each row is one stop for Tab', async () => {
    const { user } = await rules()
    stop('Cover', 'Fill gaps').focus()
    await user.keyboard('{ArrowRight}')
    expect(stop('Cover', 'Add beside')).toHaveFocus()
    expect(chosen('Cover')).toBe('Add beside')
    await user.keyboard('{End}')
    expect(chosen('Cover')).toBe('Ask me')
    await user.keyboard('{ArrowRight}{Home}')
    expect(chosen('Cover')).toBe('Skip')
    await user.keyboard('{ArrowLeft}')
    expect(stop('Cover', 'Skip')).toHaveFocus()
    await user.tab()
    expect(track('Cover')).not.toContainElement(document.activeElement as HTMLElement)
    expect(document.activeElement).toHaveAttribute('role', 'radio')
  })

  test('a drag asks for one plan, on release, and the next click counts', async () => {
    const { plans } = await rules()
    measure()
    await press('Cover', 150)
    for (const x of [190, 260, 350, 340]) await move(x)
    expect([chosen('Cover'), plans()]).toEqual(['Fill gaps', 0])
    expect(stop('Cover', 'Overwrite')).toHaveClass('preview')
    await release(340)
    expect(chosen('Cover')).toBe('Overwrite')
    // The click of this release, which the browser may send to the stop below the pointer.
    await click(stop('Cover', 'Fill gaps'))
    expect([chosen('Cover'), plans()]).toEqual(['Overwrite', 1])

    await press('Cover', 50)
    await release(50)
    await click(stop('Cover', 'Skip'))
    expect([chosen('Cover'), plans()]).toEqual(['Skip', 2])
  })

  test('mouse, keyboard and drag give the same plan', async () => {
    const { user } = await rules('media')
    const results: string[] = []
    const note = async () => {
      await settled()
      results.push(JSON.stringify(wizard.plan!.kinds))
      await user.click(button('Undo last rule change'))
      await settled()
    }
    await user.click(stop('Cover', 'Overwrite'))
    await note()
    stop('Cover', 'Fill gaps').focus()
    await user.keyboard('{ArrowRight}')
    await user.keyboard('{ArrowRight}')
    await note()
    await user.click(button('Undo last rule change'))
    await settled()
    measure()
    await press('Cover', 150)
    await move(350)
    await release(350)
    await note()
    expect(new Set(results).size).toBe(1)
  })

  test.each([
    ['the system takes the pointer', () => fireEvent.pointerCancel(window, at(350))],
    ['the window loses the focus', () => fireEvent.blur(window)],
    ['Escape is pressed', () => fireEvent.keyDown(window, { key: 'Escape' })],
  ])('a drag changes nothing when %s', async (_, stopIt) => {
    const { plans } = await rules()
    measure()
    await press('Cover', 150)
    await move(350)
    await stopIt()
    await release(350)
    await click(stop('Cover', 'Overwrite'))
    expect([chosen('Cover'), plans()]).toEqual(['Fill gaps', 0])
    // Escape ended the drag and not the page.
    expect(wizard.step).toBe('rules')
    await press('Cover', 350)
    await release(350)
    await click(stop('Cover', 'Overwrite'))
    expect(chosen('Cover')).toBe('Overwrite')
  })

  test('a press that hardly moves is a click', async () => {
    await rules()
    measure()
    await press('Cover', 199)
    await move(202)
    await release(202)
    await click(stop('Cover', 'Fill gaps'))
    expect(chosen('Cover')).toBe('Fill gaps')
  })
})

describe('pages and groups', () => {
  test('a group acts on its own page, and text has no Add beside', async () => {
    const { user } = await rules()
    await user.click(stop('All media', 'Skip'))
    await user.click(stop('Video', 'Overwrite'))
    expect(chosen('All media')).toBe('')
    expect(screen.getAllByText('Mixed')[0]).toBeVisible()
    expect(button(/^Media 1\//)).toHaveAttribute('aria-pressed', 'true')
    await user.click(button(/^Details (\d+)\/\1$/))
    expect(chosen('All details')).toBe('Fill gaps')
    expect(chosen('Title')).toBe('Fill gaps')
    expect(screen.queryByRole('radio', { name: 'Add beside' })).toBeNull()
    await user.click(stop('All details', 'Skip'))
    await user.click(button(/^Media/))
    expect([chosen('Video'), chosen('Cover')]).toEqual(['Overwrite', 'Skip'])
  })

  test('the numbers are those of the plan', async () => {
    const { user } = await rules('media')
    await user.click(stop('Cover', 'Ask me'))
    await settled()
    const cover = kind('cover')
    expect(cover.unanswered).toBeGreaterThan(0)
    expect(planned('Cover')).toContain(`${cover.unanswered} to ask`)
    expect(track('Cover')).toHaveAccessibleDescription(new RegExp(`^${cover.differ} differ`))
    expect(button(`Compare ${wizard.plan!.unanswered}`)).toBeEnabled()
  })

  test('with only new games a kind comes or stays', async () => {
    await rules('everything', (world) => (world.games = []))
    expect(wizard.plan!.existingGames).toBe(0)
    const stops = within(track('Cover')).getAllByRole('radio')
    expect(stops.map((one) => one.getAttribute('aria-label'))).toEqual(['Skip', 'Include'])
    expect(chosen('Cover')).toBe('Include')
    expect(screen.queryByText(/differ$/)).toBeNull()
    expect(screen.queryByLabelText('Preset for media and details')).toBeNull()
  })
})

describe('whole sets', () => {
  const preset = () => screen.getByLabelText<HTMLSelectElement>('Preset for media and details')
  const shown = () => preset().selectedOptions[0]!.textContent

  test('a preset covers both pages, and Overwrite asks first', async () => {
    const { user } = await rules()
    await user.selectOptions(preset(), 'Overwrite all')
    const dialog = await screen.findByRole('dialog', { name: 'Overwrite across both pages?' })
    await user.click(within(dialog).getByRole('button', { name: 'Cancel' }))
    expect([chosen('Cover'), wizard.choices!.rule]).toEqual(['Fill gaps', 'fill'])
    await user.selectOptions(preset(), 'Overwrite all')
    await user.click(button('Use Overwrite'))
    expect(wizard.choices).toMatchObject({ rule: 'overwrite', kinds: {}, includeVideos: true })
    await user.click(button(/^Details/))
    expect(chosen('All details')).toBe('Overwrite')
    await user.click(stop('Genre', 'Skip'))
    expect(shown()).toBe('Custom rules')
    await user.click(button('Reset to Fill gaps'))
    expect([shown(), wizard.choices!.rule]).toEqual(['Fill all gaps', 'fill'])
  })

  test('Undo takes back whole changes one by one', async () => {
    const { user } = await rules()
    expect(button('Undo last rule change')).toBeDisabled()
    await user.click(stop('Cover', 'Overwrite'))
    await user.click(stop('All media', 'Ask me'))
    await user.click(button('Undo last rule change'))
    expect([chosen('Cover'), chosen('Screenshot')]).toEqual(['Overwrite', 'Fill gaps'])
    await user.click(button('Undo last rule change'))
    expect(chosen('All media')).toBe('Fill gaps')
    expect(button('Undo last rule change')).toBeDisabled()
  })

  test('Cancel brings back the rules from before, Back keeps the new ones', async () => {
    const { user } = await rules()
    await user.click(stop('Cover', 'Skip'))
    await user.click(button('Back'))
    await heading('What do you want from BIG CARD?')
    await user.click(button('Edit rules'))
    await heading('Import rules')
    await settled()
    const plan = wizard.plan
    await user.click(stop('All media', 'Ask me'))
    await user.click(button('Cancel'))
    await heading('What do you want from BIG CARD?')
    expect(wizard.ruleOf('cover')).toBe('skip')
    expect(wizard.ruleOf('screenshot')).toBe('fill')
    expect(wizard.plan!.kinds).toEqual(plan!.kinds)
  })

  test('Videos only for games of the vault fills missing videos and nothing else', async () => {
    const { user, api } = await rules('media')
    await user.click(button(/^Details/))
    await user.click(button('Videos only'))
    await settled()
    expect(button('Videos only')).toHaveAttribute('aria-pressed', 'true')
    expect([chosen('Video'), chosen('Cover')]).toEqual(['Fill gaps', 'Skip'])
    const plan = wizard.plan!
    expect([plan.newGames, plan.filledDetails, plan.replaced]).toEqual([0, 0, 0])
    expect(plan.media.map((one) => one.kind)).toEqual(['video'])
    await user.click(stop('Video', 'Overwrite'))
    await settled()
    expect(kind('video').planned).toBe(
      plan.kinds.find((one) => one.kind === 'video')!.planned + kind('video').differ,
    )
    // Kinds that no chosen game has are skipped as well.
    const planImport = vi.spyOn(api, 'planImport')
    await user.click(stop('Video', 'Fill gaps'))
    const { kinds } = planImport.mock.calls.at(-1)![1]
    expect(Object.entries(kinds).filter(([, rule]) => rule !== 'skip')).toEqual([['video', 'fill']])
    expect(kinds.bezel).toBe('skip')
  })

  test('Videos only names the new games and leads back to the choice of games', async () => {
    const { user } = await rules()
    await user.click(button('Videos only'))
    const dialog = await screen.findByRole('dialog', { name: 'Keep new games in this import?' })
    expect(dialog).toHaveTextContent(/[\d,]+ new games will still be added/)
    await user.click(within(dialog).getByRole('button', { name: 'What to import' }))
    await heading('What do you want from BIG CARD?')
    expect(wizard.choices!.rule).toBe('fill')
    await user.click(button('Edit rules'))
    await user.click(await screen.findByRole('button', { name: 'Videos only' }))
    await user.click(button('Keep game selection'))
    await settled()
    expect(wizard.plan!.newGames).toBeGreaterThan(0)
    expect(wizard.plan!.media.map((one) => one.kind)).toEqual(['video'])
  })

  test('nothing chosen can’t go on', async () => {
    const { user } = await rules('media', (_, api) => {
      // A card without saved games, which come along with everything else.
      const { planImport } = api
      api.planImport = async (...given) => {
        const plan = await planImport(...given)
        return plan.kinds.some((one) => one.planned) ? plan : { ...plan, blockers: ['nothing_new'] }
      }
    })
    await user.click(stop('All media', 'Skip'))
    await user.click(button(/^Details/))
    await user.click(stop('All details', 'Skip'))
    await settled()
    expect(screen.getByText('Nothing selected')).toBeVisible()
    await waitFor(() => expect(button('Review import')).toBeDisabled())
  })
})

describe('a large collection', () => {
  test('late answers don’t count, and no change reads the source again', async () => {
    const waiting: (() => void)[] = []
    let hold = false
    const { user, api } = await rules('everything', (_, api) => {
      const { planImport } = api
      api.planImport = async (...given) => {
        const plan = await planImport(...given)
        if (hold) await new Promise<void>((resolve) => waiting.push(resolve))
        return plan
      }
    })
    const scanSource = vi.spyOn(api, 'scanSource')
    hold = true
    await user.click(stop('Cover', 'Skip'))
    await user.click(stop('Screenshot', 'Skip'))
    expect(button('Review import')).toBeDisabled()
    await waitFor(() => expect(waiting).toHaveLength(2))
    waiting[1]!()
    await settled()
    const plan = wizard.plan
    waiting[0]!()
    await new Promise((resolve) => setTimeout(resolve))
    expect(wizard.plan).toBe(plan)
    expect([kind('cover').planned, kind('screenshot').planned]).toEqual([0, 0])
    expect(scanSource).not.toHaveBeenCalled()
  })

  test('a change that fails goes back, with its Undo', async () => {
    let fail = false
    const { user } = await rules('everything', (_, api) => {
      const { planImport } = api
      api.planImport = async (...given) => {
        if (fail) throw { kind: 'refused', message: 'The engine stopped.' }
        return planImport(...given)
      }
    })
    await user.click(stop('Cover', 'Skip'))
    await settled()
    fail = true
    await user.click(stop('Cover', 'Ask me'))
    await settled()
    expect(chosen('Cover')).toBe('Skip')
    expect(wizard.undoable).toHaveLength(1)
  })
})

describe('with the other steps', () => {
  test('before the games are chosen the page leads back to What to import', async () => {
    const { user } = await rules()
    await user.click(button('Back'))
    await user.click(await screen.findByRole('radio', { name: /^Only a part/ }))
    await settled()
    await user.click(button('Edit rules'))
    await heading('Import rules')
    // The kinds of the whole collection, because no game is chosen yet.
    expect(screen.getByText('No games chosen yet')).toBeVisible()
    expect(planned('Cover')).toBe('—')
    await user.click(button('Videos only'))
    await user.click(button('Done'))
    await heading('What do you want from BIG CARD?')
    await user.click(button('Continue'))
    await user.click(await screen.findByRole('checkbox', { name: 'Select Game Boy' }))
    await settled()
    expect(wizard.plan!.media.map((one) => one.kind)).toEqual(['video'])
    await user.click(screen.getByRole('checkbox', { name: 'Select Super Nintendo' }))
    await settled()
    expect(wizard.plan!.media.map((one) => one.kind)).toEqual(['video'])
    expect(wizard.plan!.kinds.reduce((sum, one) => sum + one.planned, 0)).toBe(
      kind('video').planned,
    )
  })

  test('the review edits the rules and comes back with the new numbers', async () => {
    const { user } = await rules()
    await user.click(stop('Cover', 'Overwrite'))
    await settled()
    await user.click(button('Review import'))
    expect(await heading('Review import')).toHaveFocus()
    expect(screen.getByText('Cover').closest('li')).toHaveTextContent(/Overwrite/)
    expect(screen.getByText(/change\. The old ones are kept\.$/)).toBeVisible()
    await user.click(button('Edit rules'))
    await heading('Import rules')
    await user.click(stop('Cover', 'Skip'))
    await user.click(button('Cancel'))
    await heading('Review import')
    expect(wizard.ruleOf('cover')).toBe('overwrite')
    await user.click(button('Edit rules'))
    await user.click(stop('Cover', 'Skip'))
    await settled()
    await user.click(button('Review import'))
    await heading('Review import')
    expect(screen.getByText('1 kind left out')).toBeVisible()
  })

  test('another rule drops the answers of its kind only, and Undo brings them back', async () => {
    const { user } = await rules('everything')
    await user.click(stop('All media', 'Ask me'))
    await settled()
    await wizard.loadQuestions()
    const of = (kind: string) => wizard.questions.find((one) => one.kind === kind)!
    wizard.answer(of('cover'), 'mine', true)
    wizard.answer(of('screenshot'), 'new', false)
    await settled()
    const { answers, rest } = wizard.choices!
    await user.click(stop('Cover', 'Overwrite'))
    expect(wizard.choices!.answers.map((one) => one.kind)).toEqual(['screenshot'])
    expect(wizard.choices!.rest).toEqual({})
    await user.click(button('Undo last rule change'))
    expect([wizard.choices!.answers, wizard.choices!.rest]).toEqual([answers, rest])
  })

  test('another source starts with Fill gaps', async () => {
    const { user } = await rules()
    await user.click(stop('All media', 'Ask me'))
    wizard.choose('/Volumes/OLD CARD')
    await heading('What do you want from OLD CARD?')
    const { rule, kinds, answers } = wizard.choices as ImportChoices
    expect({ rule, kinds, answers }).toEqual({ rule: 'fill', kinds: {}, answers: [] })
  })
})
