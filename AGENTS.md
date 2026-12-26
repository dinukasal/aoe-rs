# Agent notes

## Deploy

The browser build is live at https://dinuka.blog/aoe/. It is served by GitHub
Pages from a separate repo, `dinukasal.github.io` (branch `master`), checked out
at `~/dev/dinukasal.github.io`. Pushing this repo does not deploy anything.

1. Run `cargo test`.
2. Build the browser version: `./web.sh --build` (writes `web/aoe.wasm`, which is
   gitignored here).
3. Copy it: `cp web/aoe.wasm ~/dev/dinukasal.github.io/public/aoe/`. If
   `web/index.html` or `web/mq_js_bundle.js` changed, copy those too.
4. In the site repo, commit only `public/aoe` and push. The "Deploy to GitHub
   Pages" workflow takes about a minute; follow it with `gh run watch`.
5. Check that the live file matches the build:
   `curl -sL "https://dinuka.blog/aoe/aoe.wasm?v=$(date +%s)" | shasum` against
   `shasum web/aoe.wasm`.

## Multiplayer server

v2 (game page + multiplayer WebSocket) runs on the GPU PC in the Docker
container `age-of-rust`, port 8791, files in `~/age-of-rust`. GitHub Pages cannot
host it. It is public at https://aoe.welandapola.com through the Cloudflare tunnel
(managed in the Cloudflare dashboard, to `localhost:8791`), and the page on
dinuka.blog connects to it for multiplayer. Always deploy both together: players
on different builds drift apart. To update it:

1. Run `cargo test`, `bun test server` and `./web.sh --build`.
2. `rsync -aR server/server.ts web/index.html web/aoe.wasm web/mq_js_bundle.js <gpu-pc>:age-of-rust/`
3. On the GPU PC: `docker restart age-of-rust` (this ends running matches).
4. Check `http://<gpu-pc>:8791/health`.

The container was created with
`docker run -d --name age-of-rust --restart unless-stopped --memory 256m --user 1000:1000 -p 8791:8791 -v ~/age-of-rust:/app:ro oven/bun:1-alpine bun /app/server/server.ts`.

## How the game's rules are wired

- Anything a player does to the world must be an `Order` (`src/game.rs`) sent
  through `Game::order`, never a direct change: multiplayer replays orders on
  every computer. Check ownership in `apply_order`, because orders can come from
  other players. A new order needs no server change, but all players need the
  same build.
- New saved fields on `Entity` or `Game` need `#[serde(default)]`, so that old
  saves still load.

## Changes made in December 2026

- **Delete / cancel** (`Order::Delete`, Delete or Backspace, and a button):
  removes your own units and buildings. A foundation refunds its unbuilt share,
  queued training is refunded in full, finished things refund nothing. The last
  Town Center cannot be deleted, since that would lose the game at once.
- **Gate lock** (`Order::Lock`, `L`, and a button): a locked gate blocks
  everyone, its owner included, and units already walking through are rerouted.
  Unlocked gates still let enemies pass. Known limit: the computer opponent
  does not break through a fully closed wall to reach a base.
- **Farmers keep their farm** (`resume_gather`): after a drop-off a villager
  returns to the farm it was given. Trees, mines and berries still use the
  nearest node, on purpose. Right-clicking an unfinished farm now builds it.
- **Campaign**: 14 missions in `src/levels.rs`. Missions 7-14 retell historical
  battles, some with a set people (`civs`). Each has a `story`, shown before it
  starts. Add new missions at the end: progress is saved by position.
- **Sound** (`src/sfx.rs`, `src/music.rs`): still made in code, now with struck
  wood and metal, brass, filtered noise and room echo. Repeated effects rotate
  through `pitches`. `Mine` and `Crumble` are new.

To check a screen without playing:
`AOE_SCREEN=levels AOE_SCREENSHOT=out.png cargo run` (also `briefing`,
`gallery`, `menu`, `maps`, `escape`).
