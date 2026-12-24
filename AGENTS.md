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
host it. To update it:

1. Run `cargo test`, `bun test server` and `./web.sh --build`.
2. `rsync -aR server/server.ts web/index.html web/aoe.wasm web/mq_js_bundle.js <gpu-pc>:age-of-rust/`
3. On the GPU PC: `docker restart age-of-rust` (this ends running matches).
4. Check `http://<gpu-pc>:8791/health`.

The container was created with
`docker run -d --name age-of-rust --restart unless-stopped --memory 256m --user 1000:1000 -p 8791:8791 -v ~/age-of-rust:/app:ro oven/bun:1-alpine bun /app/server/server.ts`.
