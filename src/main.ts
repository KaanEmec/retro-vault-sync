import { isTauri } from '@tauri-apps/api/core'
import { mount } from 'svelte'
import App from './App.svelte'
import './app.css'
import { useApi } from './lib/api'

// `npm run dev` in a browser shows the invented vault. Builds never contain it.
// `?games=100000` makes it large, to feel how the list behaves then.
if (import.meta.env.DEV && !isTauri()) {
  const { createMock, manyGames } = await import('./lib/mock')
  const games = Number(new URLSearchParams(location.search).get('games'))
  useApi(createMock(games ? manyGames(games) : undefined).api)
}

mount(App, { target: document.getElementById('app')! })
