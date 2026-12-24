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
