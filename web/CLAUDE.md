# CLAUDE.md

This is the `web/` part of the tardigrade repo: the landing page. The tool it
advertises is the Rust workspace at the repo root (see the top-level
[CLAUDE.md](../CLAUDE.md)).

## What this is

A static [Astro](https://astro.build/) 5 site with the `@astrojs/preact`
integration and TypeScript, copied from silverfish's site (and through it
katydid's, foxtrot's and dorado's): same stack, same theme-toggle pattern,
same stylesheet and class names, so the sites read as one family.

- `astro.config.mjs` sets `build: { format: "file" }` so routes emit flat
  `name.html` files for static hosts.
- `src/layouts/Layout.astro` is the shared shell. An inline script resolves
  the theme before first paint: a stored choice
  (`localStorage["tardigrade-theme"]`) wins, otherwise it follows the system
  and keeps following it until the user picks.
- `src/components/ThemeToggle.tsx` is a Preact island (`client:load`) that
  flips and persists the theme. It is the only script on the page.
- `src/styles/global.css` is silverfish's, which is dorado's palette value
  for value. If dorado's palette changes, change it here too. Only the
  `.limits` rule at the end and the screenshot frame's width and aspect
  ratio (the captures are 1620 x 1045) are this family's own.
- `src/pages/index.astro` is the page. Its content is data at the top of the
  file (techniques, languages, knobs, packing, safety, limits) rendered by the markup
  below.
- `public/favicon.svg` is the icon, a tardigrade in plain SVG, shown beside
  the wordmark too.
- `public/screenshots/` holds the six window captures, written by
  `../scripts/screenshots.sh`: the release-flags tool, a finished UPX run
  and the UPX advanced options, each light and dark (the page uses the
  first two pairs). CSS shows the one matching the page theme
  (`.shot-light` / `.shot-dark`). They are rendered headless (the GUI's
  `shot` example), of a `cargo new` sample and of copies of tardigrade's
  own binaries packed by the real UPX. Never capture a third-party
  program, or a path under a home folder.

## Conventions

- No em dashes anywhere.
- The copy is persuasive but truthful. No invented numbers or output: the
  command-line samples are real runs (a `cargo new` hello world for build,
  a `cargo new` sample with `opt-level = 3 # keep it fast` for flags), cut
  only where marked; re-run them if the output changes.
- Lead with the techniques, not with UPX: packing is the last, optional one
  and depends on the platform. Keep UPX out of the title and the hero.
- State the limits plainly (the `limits` list): UPX-packed macOS programs
  were killed at launch on Apple silicon; Rust, Go, Zig and CMake only;
  only Rust and CMake install; panic = "abort" changes behaviour; not released. The Zig sizes
  (2,047,632 and 165,216 bytes) are `zig init`'s sample on Apple silicon,
  Zig 0.16.
- Keep the stack minimal: Astro + Preact + TypeScript. Do not add a UI
  framework or dependencies without asking first.
- `REPO` in `src/pages/index.astro` is the single source for the repository
  URL; update it there once the repository is published.

## Deploy

A push to `main` that touches `web/` (or `salpa.yaml`, or the workflow)
deploys the page to `tardigrade.alleato.dev`: `.github/workflows/deploy-site.yml`
runs `salpa deploy`, which builds `web/`, syncs `web/dist` to the bucket and
invalidates CloudFront, as `../salpa.yaml` says. The bucket, the CDN and the
deploy role still have to be provisioned in the infrastructure repo
(`nycjv321-infrastructure`, `projects/tardigrade`).

## Verify

```
npm install
npm run build
```

A successful `npm run build` (static output in `dist/`) is the check. Then
look at it in both themes and at a phone width: a rendered page is the one
artifact no build step inspects.
