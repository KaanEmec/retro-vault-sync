# Retro Vault Sync

Curate once. Deploy anywhere.

A desktop app for collectors. It imports existing retro game libraries into one portable vault, keeps every game, picture and edit, and exports ready-to-use libraries for ES-DE, RetroArch, Batocera, handheld firmware and more.

Work in progress. No target has been tried on a real device yet.

- [ARCHITECTURE.md](ARCHITECTURE.md) says where code belongs.
- Licence: [GPL-3.0](LICENSE).

## Development

Needs stable Rust, Node 24 or newer and the [system packages of Tauri 2](https://v2.tauri.app/start/prerequisites/).

```sh
npm ci
npm run tauri dev     # the app
npm run dev           # only the window, with invented games, at http://127.0.0.1:1420
npm run tauri build
npm run check && npm test && cargo test --workspace
```
