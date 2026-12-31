// For the tests of Export: the way there, and small changes to what the engine answers.

import { screen } from '@testing-library/svelte'
import type { Api } from '../../lib/api'
import type { ExportPlan } from '../../lib/types'
import { openApp } from '../../open-app'

type Options = Parameters<typeof openApp>[0]
type User = Awaited<ReturnType<typeof openApp>>['user']

export async function openExport(options?: Options) {
  const opened = await openApp(options)
  await opened.user.click(screen.getByRole('button', { name: /^Export/ }))
  await screen.findAllByRole('button', { name: /RETRO/ })
  return opened
}

/** Goes on to the review of an export to `/Games/Library`. */
export async function openReview(format: string, platform?: string, options?: Options) {
  const opened = await openExport(options)
  await chooseLibrary(opened.user, format, platform)
  return opened
}

export async function chooseLibrary(user: User, format: string, platform?: string) {
  await user.click(screen.getByRole('button', { name: /^Local folder/ }))
  await screen.findByText('/Games/Library', { selector: 'b' })
  await user.selectOptions(screen.getByLabelText('Format'), format)
  if (platform) await user.selectOptions(screen.getByLabelText('Target platform'), platform)
  await user.click(screen.getByRole('button', { name: 'Review export' }))
  await screen.findByRole('complementary')
}

/** Changes every plan before the window gets it. */
export function changePlans(api: Api, change: (plan: ExportPlan) => Partial<ExportPlan>) {
  const plan = api.planExport
  api.planExport = async (request) => {
    const answer = await plan(request)
    return { ...answer, ...change(answer) }
  }
}

export const headline = () => screen.getAllByRole('heading', { level: 2 }).at(-1)!
export const startButton = () => screen.getByRole('button', { name: /^Export [\d,]+ games?$/ })
export const summary = () => screen.getByRole('complementary')
