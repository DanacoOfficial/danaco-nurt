<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/README.md -->
<!-- Responsibility:   Documents README.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.13, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# The website of Danaco Nurt

The directory `website/` holds the public website of Danaco Nurt: the product, AI, quality, architecture, design and project pages in English and Polish, the documentation of the repository imported at build time, the identity files and the training packages to download. The site is static; the build writes plain files to `website/dist/`, which any web server can publish.

The site is written from the ground up with Astro 7 and TypeScript. It uses no page template and no component kit. Third-party parts are libraries and assets only: Astro and its MDX and sitemap integrations, the Sätteri Markdown processor, Shiki for code highlighting, three.js for the three-dimensional mark, fflate for the download archives, Pagefind for the search index, the typefaces Geist and Geist Mono, and the Lucide icon set.

## 1. Commands

All commands run in the directory `website/`. Node.js 22.12 or later is required; the search index needs the program `pagefind` 1.5 on the `PATH`.

| Command | Effect |
|---|---|
| `npm ci` | installs the dependencies recorded in `package-lock.json` |
| `npm run dev` | serves the site with reloading at `http://localhost:4321/` |
| `npm run build` | packs the downloads, writes the diagrams and the charts, builds the site into `dist/` and writes the search index into `dist/pagefind/` |
| `npm run build:site` | packs the downloads, writes the diagrams and the charts and builds the site without the search index |
| `npm run sync` | copies the installers and the JSON schemas of the repository into `public/` (`/install.sh`, `/install.ps1`, `/schema/`) |
| `npm run downloads` | packs the downloads into `public/downloads/` and writes their manifest |
| `npm run diagrams` | writes the diagrams of the pages as SVG files, one English and one Polish file for each, into `src/assets/diagrams/`; with `-- --check` it writes nothing and fails when a file differs from the drawing of the script |
| `npm run charts` | draws the charts of the pages from the data of the repository (the command catalog, the benchmark tasks, the crate graph, the error codes, the changelog, the release targets and the recorded runs) into `src/generated/charts/`, an SVG file and a file of the table of the data for each chart and language; `build`, `build:site` and `dev` run it first, and the directory is not tracked by git |
| `npm run training -- --nurt <nurt> --nurt-bench <nurt-bench>` | rebuilds the training packages in `training/` from the repository |
| `npm run build:search` | writes the search index of an existing `dist/` |
| `npm run preview` | serves `dist/` as built |
| `npm run check` | runs the checks below, in order, and checks that the committed diagrams agree with their script |
| `npm run check:i18n` | every English page has a Polish page with the same structure |
| `npm run check:content` | every page of `config/sections.ts` exists in both languages and keeps the page contract |
| `npm run check:links` | every internal link and resource of `dist/` resolves, including fragments |
| `npm run check:markup` | no page of `dist/` has an element that is not an element of HTML or SVG (text in angle brackets read as a tag) , content after the end of the document or a backtick left in its text (Markdown that was not read) |
| `npm run check:charts` | the generated charts equal a fresh drawing from the present data of the repository, every chart of a page of `dist/` carries the hash of that data, has a title, a description and a table of its data, and each chart stands on the same pages in both languages; it also checks that the diagrams of `src/assets/diagrams/` agree with `scripts/build-diagrams.mjs` |
| `npm run check:seo` | every page of `dist/` has one title of at most 60 characters and one description of 70 to 160 characters, no two pages of one language share a title, and the sitemap lists exactly the pages open to indexing |
| `npm run indexnow -- <release directory> [--dry-run]` | after a release is live, sends the addresses of its sitemap to IndexNow (Bing and the other engines that take part); the key is `indexNowKey` in `config/seo.ts` and its file is in `public/` |

The build must run in `website/`: the import of the documentation and the counted numbers read the parent directory as the repository.

Three review scripts open a served site in a headless browser. They need `puppeteer-core` and a browser from the environment (`PUPPETEER_EXECUTABLE_PATH`); neither is a dependency of the package.

| Script | Effect |
|---|---|
| `node scripts/review-audit.cjs <base address> <widths> [address pattern]` | opens every page found in `dist/` at each width and reports layout defects (horizontal scroll, elements outside the window, empty bands beside the text, cut words in tables, English documentation text on Polish pages), then clicks through the menu, the theme, the language switch, the install tabs, the feature tour, the search, the copy button and the pages for a missing address |
| `node scripts/review-contrast.cjs <base address> <addresses…>` | measures every visible text of the given pages against its solid ground in the light and in the dark theme and lists the texts below 4.5 : 1 (3 : 1 for large text); `REVIEW_WIDTH` sets the width of the window (1440 by default), and on a narrow window the menu is opened first |
| `node scripts/review-screens.cjs <base address> <directory> <width or WxH> <address> [screens]` | writes screenshots of one page, one per screen of the window; `REVIEW_THEME` chooses the theme and `REVIEW_CLICK` clicks a selector first |

The built pages are valid HTML: the Nu Html Checker, where the environment has it, reports no error with `vnu --errors-only --skip-non-html dist/`.

## 2. Deployment address

One build serves one address. The address is chosen by environment variables read in `config/site.ts`; no file has to be edited.

| Variable | Values | Default | Meaning |
|---|---|---|---|
| `SITE_MODE` | `subdomain`, `path` | `subdomain` | `subdomain` builds for `https://nurt.danaco-group.pl/`; `path` builds for `https://www.danaco-group.pl/nurt/` |
| `SITE_URL` | an origin | from the mode | overrides the origin, for example for a staging host |
| `SITE_BASE` | a path that starts and ends with `/` | from the mode | overrides the path under the origin |

```sh
SITE_MODE=subdomain npm run build
SITE_MODE=path npm run build
SITE_MODE=path SITE_BASE=/nurt/ npm run check:links
```

Every internal address of the site passes through `withBase` in `src/lib/urls.ts`, and links written in Markdown and MDX receive the base from `src/lib/markdown/hast-base.ts`. `check:links` reads `SITE_BASE`, so a build for a path is checked with the same value.

Mounting the site means publishing the content of `dist/` at the chosen address. For the subdomain, `dist/` is the document root of `nurt.danaco-group.pl`. For the path, `dist/` is served under `/nurt/` of `www.danaco-group.pl`. The server must serve `index.html` for a directory address, serve `404.html` with status 404 for a missing address, and may cache everything under `_assets/` without limit, because those file names carry a content hash.

## 3. Publication

The site is published at `https://nurt.danaco-group.pl/` (`SITE_MODE=subdomain`, the default). The subdomain suits the site for four reasons: the installers, the identifiers of the JSON schemas and the quick install commands already use that origin; the site has its own security headers, which a path of the corporate site could not carry; it is released independently of the corporate site; and its addresses (`/`, `/pl/`, `/docs/`) stay the same wherever it is served.

`npm run build` produces `dist/`, which holds the whole site: the pages, `_assets/`, `pagefind/`, `downloads/`, `install.sh`, `install.ps1` and `schema/`. A release is a copy of `dist/` in `releases/website/<date>-<commit>/` of the project directory of the product on the server, built by `danaco-release build website` from a commit pushed to GitHub (recipe: `deploy/release.conf`, `deploy/steps/build-website`); the symbolic link `environments/production/website/current` points to the release in service, and the web server reads the files through it. Returning to an earlier release is `danaco-release rollback website`, which swaps `current` and `previous`.

The site of a version is built with the repository at the tag of that version. The documentation, the specification, the schemas, the installers and the counted numbers are read from the directories beside `website/`, so a build on a tree older than the tag publishes the documentation of that older tree; the Polish translations in `translations/pl/` follow the documentation of the tag. `scripts/build-at-tag.sh <tag> <output directory> [<website revision>]` makes such a build: it places `website/` of the revision (HEAD by default) on the tree of the tag in a temporary worktree, runs `npm run build` and `npm run check` there, copies `dist/` to the output directory and writes the file `RELEASE` with both revisions. The repository and its branches stay as they are.

The server needs the following rules for the site. Every address of a directory serves its `index.html`; a missing address answers 404 with `404.html`; `_assets/` and `downloads/` may be cached without limit because their names carry a hash or a version; HTML, `install.sh` and `install.ps1` are revalidated on every request; the policy of the content allows scripts and styles of the site itself, inline scripts of the pages and WebAssembly of the search (`script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'`).

The corporate site `www.danaco-group.pl` introduces the product on the page `danaco-nurt.html`, which links to this site.

## 4. Structure

| Path | Content |
|---|---|
| `astro.config.ts` | the build: integrations, Markdown processing, code highlighting with the Nurt grammar of `editors/textmate` |
| `config/site.ts` | the deployment address, the product version and date, the repository address and revision |
| `config/i18n.ts` | the languages and their address prefixes |
| `config/navigation.ts` | the header navigation, the footer columns, the legal links |
| `config/sections.ts` | the authored pages of each section, in order |
| `config/docs.ts` | which directories of the repository become which documentation sections |
| `config/downloads.json` | the downloads of the site: the identity files and the training packages, with their titles in both languages |
| `config/seo.ts`, `config/search.ts`, `config/theme.ts`, `config/icons.ts` | metadata defaults, search limits, colour themes, the icons in use |
| `src/content/pages/<locale>/<section>/<slug>.mdx` | the authored pages; `authoring.md` is their contract |
| `src/content.config.ts` | the content collections and their schemas |
| `src/lib/docs/` | the import of the documentation: front matter, link rewriting, the loader, the navigation model |
| `src/lib/urls.ts`, `src/lib/pages.ts` | addresses and page lookups |
| `src/i18n/` | the interface strings of both languages |
| `src/data/facts.ts` | every number the site quotes, with its source; pages use `<Fact id="…" />` |
| `src/data/home-page/`, `src/data/session.ts` | the content of the home page and the recorded terminal session |
| `src/components/base`, `brand`, `layout`, `content`, `sections`, `docs`, `motion`, `pages` | the components, one file each, grouped by role; `content/Chart.astro` and `content/Diagram.astro` place the charts and the diagrams |
| `src/layouts/` | the document, the page and the documentation layouts |
| `src/styles/` | the foundation: tokens, fonts, reset, base, typography, layout, utilities, motion, print |
| `src/styles/components/` | one style file for each component |
| `src/scripts/` | the browser scripts: theme, menu, table of contents, code copy, search |
| `src/scripts/motion/` | the motion layer: entrances, counters, tilting cards, the terminal session, the WebGL mark |
| `src/pages/` | the routes; each file only selects a page component |
| `training/` | the training packages: pairs, chat conversations, tool calls, tool definitions and the documentation corpus, with `manifest.json` |
| `src/assets/diagrams/` | the diagrams as static SVG files, `<name>.en.svg` and `<name>.pl.svg`; generated by `npm run diagrams` |
| `src/generated/charts/` | the charts drawn from the data of the repository, an SVG and a JSON file for each chart and language; written by `npm run charts`, not tracked |
| `src/data/measured-runs.json` | the runs recorded for a release (passed, failed and skipped), which the chart on the page Testing shows |
| `scripts/` | build and check tools; `build-diagrams.mjs` and `diagrams/` draw the diagrams, `build-charts.mjs` and `charts/` draw the charts, `check-charts.mjs` checks them |
| `public/` | files published as they are: icons, the social card, the downloads of the brand |

## 5. Documentation import

The pages under `/docs/` are not copied into this directory. `src/lib/docs/loader.ts` reads `docs/` and `spec/` of the repository at build time, strips the file headers, rewrites relative links to site addresses or to the repository, and gives every page a link to its source file. The site and the repository therefore cannot disagree.

The Polish documentation is read from `translations/pl/`, where each translation lies at the repository path of its English original (`translations/pl/docs/commands/replace.md`, `translations/pl/spec/grammar.md`). A page with a translation is published under `/pl/docs/` with the same address as the English page; a page without one keeps its English address, and the Polish interface links to it. A heading of a translation may name the anchor of the English heading in braces (`## Opis {#description}`), so links to a section work in both languages. `node scripts/import-docs-translations.mjs <directory>` copies a delivered set of translations into `translations/pl/`; a file of the set replaces the file at its path, and a translation written in the repository for a file outside the set (`translations/pl/docs/commands/README.md`) stays.

Links into the repository point at the revision named by `sourceRef` in `config/site.ts`. Set it to the tag of the release when the release is published.

## 6. Downloads and training packages

`scripts/build-downloads.mjs` runs before every site build. It packs the directories named in `config/downloads.json` into ZIP archives in `public/downloads/` and writes `public/downloads/manifest.json` with the size, the number of files and the SHA-256 sum of every download. The identity archives are packed from `branding/` of the repository and the training archives from `training/`; the archives are not committed. The entries of an archive are sorted and carry the date of `archiveDate`, so the same sources give the same archive. Pages show a group of downloads with `<Downloads group="identity" />` or `<Downloads group="training" />`.

The training packages in `training/` are committed. `scripts/build_training_packs.py` rebuilds them with the executables `nurt` and `nurt-bench` of one release: it takes the candidates of `nurt-bench pairs`, sends every program to the method `check` of `nurt serve`, and writes the accepted pairs, their chat and tool-call forms, the tool definitions of every format and the documentation corpus. `training/README.md` describes the formats.

## 7. Numbers

`src/data/facts.ts` holds three kinds of numbers. Counted numbers (commands, core commands, optional groups, crates, specification documents, benchmark tasks, training pairs, tool definition formats, integration examples) are read from the repository by every build. Stated numbers quote a document of the repository. Measured numbers quote a recorded run and carry its release, platform and date in their source line; they change only when a new run is recorded.

## 8. Motion

The motion layer is optional for the reader. A script in the head sets the class `motion` on the document only when the reader has not asked for reduced motion; every animation rule in `src/styles/motion.css` applies under that class. Without scripts, without WebGL or with reduced motion the site shows the same content at rest: the studio render replaces the live mark, and the terminal session is shown complete.

The three-dimensional mark (`src/scripts/motion/mark-scene.ts`) is built from the path data of the identity, loads only on pages that contain it, and renders only while it is in view and the tab is visible.

## 9. Charts and diagrams

Data that a reader grasps faster as a picture is drawn as SVG at build time: no chart library, no script, no request to another host. Two generators write the pictures, and both run at the start of `npm run build`, `npm run build:site` and `npm run dev`, so a site built from the tree of a new release is drawn from the data of that tree.

| Generator | Writes | Content |
|---|---|---|
| `scripts/build-diagrams.mjs`, `scripts/diagrams/lib.mjs` | `src/assets/diagrams/<name>.<language>.svg` (committed) | the diagrams of flows and structures that follow the documentation: the pipeline, recording a change with undo and redo, the protocol of `nurt serve`, the installation, the release verification, the interfaces and the precedence of the configuration |
| `scripts/build-charts.mjs`, `scripts/charts/` | `src/generated/charts/<name>.<language>.svg` and `.json` (not tracked) | the charts of numbers, drawn from files of the repository |

The charts hold no number of their own. Each reader in `scripts/charts/sources.mjs` stops the build with a message when a file does not have the expected form (a count that disagrees with its index, an unknown step, a missing table), so a chart is never drawn from a misread file.

| Chart (`<Chart name="…" />`) | Page | Data read at build time |
|---|---|---|
| `command-groups` | Command catalog | `catalog/_index.toml` and the commands defined in each `catalog/*.toml` |
| `benchmark-tasks` | Benchmark of tasks | the tasks of `bench/tasks/<domain>/` and `bench/tasks/holdout.json`, by domain, platform and split |
| `crate-layers` | Modules | the layers and the crates of `tables/crate-graph.toml` |
| `error-steps` | Engine | the steps and the error codes of `spec/errors.md` |
| `release-changes` | Releases | `CHANGELOG.md` up to the version of `config/site.ts` |
| `release-targets` | Platforms and installation | the table of release archives in `packaging/README.md` |
| `measured-runs` | Testing | the recorded runs in `src/data/measured-runs.json` |
| `brand-construction` | Mark, colour and type | the grid, the paths, the cuts and the box of `branding/identity.json` and the features of `branding/print/print-geometry-values.json` |
| `brand-small-drawings` | Mark, colour and type | the paths of S16, S24 and S32 of `branding/identity.json` and the table of section 2.4 of `branding/identity.md` |
| `brand-clear-space` | Mark, colour and type | section 2.5 of `branding/identity.md` with `branding/svg/mark-color-dark.svg` and `branding/svg/lockup-horizontal-color-dark.svg` |
| `brand-palette` | Mark, colour and type | the tokens of `branding/identity.json` with the print values of section 3 of `branding/identity.md`; the contrast is computed from the HEX values by WCAG 2.1 |
| `brand-wordmark` | Mark, colour and type | the setting of `branding/identity.json`, the letter gaps of `branding/print/print-geometry-values.json` and `branding/svg/wordmark-color-dark.svg` |
| `brand-layouts` | Mark, colour and type | the layouts of `branding/identity.json` and `branding/svg/lockup-<layout>-color-dark.svg` |
| `brand-minimum-sizes` | Mark, colour and type | the table of minimum sizes of section 5 of `branding/identity.md` |
| `brand-pairings` | Mark, colour and type | the grounds and the matrix of pairings of section 6 of `branding/identity.md` with `branding/svg/mark-<variant>.svg` and `branding/svg/background-<ground>.svg` |
| `brand-variant-choice` | Identity files | the matrix of pairings of section 6 of `branding/identity.md` with the same files |
| `brand-forbidden-uses` | Identity files | the list of forbidden uses of section 6 of `branding/identity.md` and the paths and tokens of `branding/identity.json` |
| `brand-tokens` | Identity files | the colour custom properties of `branding/tokens.css`, each matched with its token of `branding/identity.json` and its contrast on graphite and on paper |
| `brand-site-contrast` | Accessibility | the pairs of colours of the site from `branding/identity.json` and `--brand-gold-text` of `website/src/styles/tokens.css`, with their contrast by WCAG 2.1 |

Every chart is a figure with the SVG inline (so it takes the colours of the active theme from the tokens, with a pattern on the second and third series so that colour is not the only difference), a caption with its source files, and the table of its data in a section that opens on request. The SVG has `role="img"`, a title and a description that states the values, and its `viewBox`, `width` and `height` fix its proportions before the styles load. The bars grow in when the figure enters the view, and the diagrams of steps light their boxes one after another, once, in under five seconds; both only under the class `motion` of the document, which is not set when the reader asks for reduced motion. The language pages use the same charts: `<Chart name="…" />` on the English page and `<Chart name="…" locale="pl" />` on the Polish page.

The charts whose names start with `brand-` are plates of the brand (`kind: 'plate'` in `scripts/charts/brand-definitions.mjs`, read by `scripts/charts/brand-sources.mjs`). A plate draws the production files of `branding/svg/` and the values of `branding/` in the colours of the identity on its own grounds, so it does not follow the theme of the page, and its figure is wider (`data-chart-kind="plate"`, at most 48 rem). A plate embeds each file of the identity as it is delivered, never a redrawn copy; a file drawn in many cells, as on the matrix of pairings, is defined once as a symbol and placed with `use`. A token, a ground, a layout or a forbidden use that `branding/` gains without a name in `brand-definitions.mjs` stops the build with a message naming the file to complete.

Content that is a structure rather than a number (a comparison, a sequence of steps, a change of state, a share of a whole, the parts of a line) is written with the content components of `src/components/content/`, which render semantic HTML in the styles of the site and need no generator:

| Component | Content | Example page |
|---|---|---|
| `<Matrix>` | a table of marks (yes, partial, no) with a highlighted column and details per cell | Danaco Nurt in numbers |
| `<Steps>` with `<Step>` | numbered steps, each with an optional code name (`code`), a label (`meta`) and a tone (`accent`, `pipe`) | Engine, Security |
| `<Transitions>` | pairs of states with an arrow between them, each with details and a tone (`accent`, `alert`) | Reliability, Design |
| `<Bars>` | parts of a whole as bars with the value, the total and the percentage | Training packages |
| `<Anatomy>` | a line of code with its parts underlined and a rule for each part | Engineering standards |

The components are global through `src/components/content/index.ts`; each has its own style file in `src/styles/components/`. Text in backticks inside their properties is rendered as code.

Each chart file carries the hash of its data. `npm run check:charts` (part of `npm run check`) draws every chart again from the present files of the repository and compares: a generated file or a built page that holds a chart drawn from older data fails the check, as does a chart that is not used on a page in both languages and a diagram that differs from its script.

### Updating the site for a release

A release changes the files that the charts read (the changelog, the catalog, the tasks, the crate graph, the error codes, the archive table), so the build of the site of the release draws the new charts without a step of its own: `npm run build` of the workflow `website.yml`, of `deploy/steps/build-website` and of `scripts/build-at-tag.sh` runs both generators. The update of the site for a release (the pull request that raises `version`, `releaseDate` and `sourceRef` in `config/site.ts`, the version of `package.json` and the authored pages) has two steps that touch the charts:

1. Raise the version in `config/site.ts`: `release-changes` lists the releases of `CHANGELOG.md` up to that version.
2. Record the runs of the release in `src/data/measured-runs.json` (version, date, and for each run the label, the platform and the counts passed, failed and skipped), together with the numbers of the page Testing and the measured numbers in `src/data/facts.ts`.

Run `npm run build` and `npm run check` before the commit.

### Adding a chart

1. Add a reader to `scripts/charts/sources.mjs` that returns plain data from a file of the repository and fails on an unexpected form.
2. Add an entry to `scripts/charts/definitions.mjs` with `sources`, `load` and `draw`. `draw` receives the canvas, the data, the function `t` that picks the English or the Polish string of a pair, and the language; it returns the height, the title, the caption, the description for screen readers and the table of the data. A label wider than its room stops the build. The viewBox is 360 units wide, which keeps the text readable on a telephone.
3. Place `<Chart name="…" />` on the English page and `<Chart name="…" locale="pl" />` on the Polish page; `npm run check:i18n` compares the components of the two pages.

## 10. Regenerating derived files

| File | Command | Source |
|---|---|---|
| `src/assets/fonts/*.woff2` | `FONT_SOURCE=<directory of the Geist fonts> npm run fonts` | the variable fonts Geist and Geist Mono, subset to the Latin ranges of English and Polish |
| `src/components/base/icon-data.ts` | `npm run icons -- <lucide.json>` | the Lucide collection of Iconify; the names come from `config/icons.ts` |
| `src/components/brand/brand-data.ts` | `python3 scripts/build_brand_data.py <identity pack>` | the mark and lockups of the approved identity 1.0.0 |
| `public/brand/`, `src/assets/brand/` | `python3 scripts/sync_brand_assets.py <identity pack> public src/assets` | the downloads, renders and mockups of the identity |

## 11. Licences of third-party parts

| Part | Licence |
|---|---|
| Astro, `@astrojs/mdx`, `@astrojs/sitemap`, `@astrojs/markdown-satteri`, Sätteri, Shiki | MIT |
| three.js | MIT |
| fflate | MIT |
| sharp | Apache-2.0 |
| yaml | ISC |
| Pagefind | MIT |
| Geist, Geist Mono | SIL Open Font License 1.1 |
| Lucide | ISC |

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
