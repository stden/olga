# osancara.com

Static catalog site for Olga Sankara's courses, **“The Path to Your True SELF through the BODY”** and **“The Path to Your True SELF through Relationships”**. The home page and inner pages have separate stylesheets. The project also includes a Remote MCP server (Streamable HTTP).

The site content is in Russian. The primary address is <http://osancara.com/>. The same pages are served at `olga.hara.center`, which also hosts the MCP server at `https://olga.hara.center/mcp`.

## Quick start

Install Node.js 26 with npm, Rust with Cargo, PostgreSQL and the PostgreSQL client tools (`psql` and `createdb`). CI runs on Linux with PostgreSQL 18. Each Rust package pins its toolchain in `rust-toolchain.toml`. If you use rustup, select the version from the [builder configuration](scripts/build/rust-toolchain.toml).

For a local development copy, start PostgreSQL and use a local role that can create databases. This example assumes the role matches your login name and can connect over the Linux socket in `/var/run/postgresql`. Adjust the socket directory or use connection URLs for your own installation. Run these commands from the project root.

```bash
createdb olga_dev
createdb olga_test
export DATABASE_URL="postgresql://$(id -un)@localhost/olga_dev?host=/var/run/postgresql"
export TEST_DATABASE_URL="postgresql://$(id -un)@localhost/olga_test?host=/var/run/postgresql"
npm ci
npm run db:seed
npm run build
npm run check:site
npm run preview
```

The preview opens at [127.0.0.1:4173](http://127.0.0.1:4173/). Set `PORT` to use another port. On the first run Cargo downloads and compiles the dependencies. Keep both database variables set for subsequent checks. For a shared server, follow [PostgreSQL setup](#postgresql-setup) to separate editor, reader and bot access.

## Site structure (64 pages)

```text
http://osancara.com/                                  ← Home page (index.html)
│
├── /start/                                            ← Where to start (a 4-step route)
│
├── /articles/                                         ← Overview articles on the theory behind both courses
│   ├── /articles/oshchushchenie-chuvstvo-i-dogadka/   ← Sensation, feeling and guess
│   ├── /articles/karty-tela-i-obrazy/                  ← Body maps and imagery
│   ├── /articles/zabota-i-privychnye-roli/             ← Care and control
│   └── /articles/kak-zamechat-peremeny/                ← The observation diary and the “River of Life”
│
├── /courses/                                          ← Course hub (how to choose, and payment terms for each course)
│   ├── /courses/cherez-telo/                          ← Course “The Path to Your True SELF through the BODY” (14 lessons, 16 initiations)
│   ├── /courses/cherez-otnosheniya/                   ← Intensive “The Path to Your True SELF through Relationships”
│   └── /courses/koridor-solntsestoyaniya/             ← Solstice Corridor
│
├── /lessons/                                          ← Catalog of 24 lessons and ceremonies from both courses
│   ├── /lessons/telo-mudraya-sistema/                 ← The body is our wise system (introduction)
│   ├── /lessons/kontakt-s-soboy/                      ← Contact with yourself (Lesson 1)
│   ├── /lessons/rastvorenie-programm/                 ← Contact with yourself and dissolving programs (Lesson 2)
│   ├── /lessons/energeticheskie-tsentry/              ← Energy centers (Lesson 3)
│   ├── /lessons/vnutrennyaya-sila/                    ← Inner strength and a cleansing ceremony (Lesson 4)
│   ├── /lessons/meridiany/                            ← The unified system of energy meridians (Lesson 5)
│   ├── /lessons/fastsii-i-slepye-zony/                ← Fascia and the body’s “blind spots” (Lesson 6)
│   ├── /lessons/serdtse-krov-limfa/                   ← Heart, circulatory and lymphatic systems (Lesson 7)
│   ├── /lessons/kostnaya-sistema/                     ← Skeletal system (Lesson 8)
│   ├── /lessons/gormonalnaya-sistema/                 ← Hormonal system and internal organs (Lesson 9)
│   ├── /lessons/nervnaya-sistema/                     ← Sympathetic and parasympathetic nervous systems (Lesson 10)
│   ├── /lessons/mozg-i-soznanie/                      ← Brain and consciousness (Lesson 11)
│   ├── /lessons/dnk-razgovor-s-ney/                   ← Our DNA and talking to it (Lesson 12)
│   ├── /lessons/tvorenie-lyubovyu/                    ← “Creation through Love” ceremony (Lesson 13 · Finale)
│   └── /lessons/otnosheniya-*/                        ← 10 lessons of the relationships course
│       (on olga.hara.center, Caddy redirects the old /lessons/lesson-* and /lessons/urok-* with 301)
│
├── /initiations/                                      ← Hub of 17 quantum initiations and attunements
│   ├── /initiations/odukhotvorenie-materii/           ← Spiritualizing matter and viewing “blind spots”
│   ├── /initiations/raskrytie-serdtsa-vysshiy-aspekt/ ← Opening the heart and connecting with the Higher Aspect
│   ├── /initiations/nastroika-rasshirennoe-soznanie/  ← Attunement to expanded consciousness (relationships course)
│   ├── /initiations/chakrovoe-dyhanie-solntse/        ← Chakra breathing and the “Sun” system
│   ├── /initiations/ognennyy-shar-vtoraya-chakra/     ← Fireball and cleansing the second chakra
│   ├── /initiations/chudesnye-meridiany-i-stihii/     ← Energy for the body, the Extraordinary Meridians and the Elements
│   ├── /initiations/ustranenie-slepyh-zon/            ← Removing blind spots
│   ├── /initiations/raskrytie-serdtsa-ochishchenie-v-plazme/ ← Opening the heart and cleansing in plasma
│   ├── /initiations/napityvanie-kostnoy-sistemy/      ← Nourishing the skeletal system
│   ├── /initiations/vklyuchenie-organov/              ← Activating the female and male organs
│   ├── /initiations/garmonizatsiya-nervnoy-sistemy/   ← Harmonizing the nervous system
│   ├── /initiations/perezapis-genotipa-tvorenie-lyubovyu/ ← Rewriting the genotype and “Creation through Love”
│   ├── /initiations/golubaya-luna/                    ← Blue Moon
│   ├── /initiations/annulyatsiya-obeshchaniy/         ← Annulling promises
│   ├── /initiations/vstrecha-s-dvoynikom/             ← Meeting your double
│   ├── /initiations/nastroika-na-resursnost/          ← Attunement to resourcefulness
│   └── /initiations/nastroika-na-lyubov/              ← Attunement to Love
│       (on olga.hara.center, Caddy redirects the old /initiations/initiation-* and /initiations/space-* with 301)
│
├── /practices/                                        ← Hub of 5 daily body and breathing practices
│   ├── /practices/utro-blagodarnosti/                 ← 01 · Morning of gratitude
│   ├── /practices/teplaya-voda-i-limfa/               ← 02 · Warm water and lymph activation
│   ├── /practices/dvizhenie-i-naturalnye-tkani/       ← 03 · Movement and natural fabrics
│   ├── /practices/dnevnik-nablyudeniy/                ← 04 · Observation diary
│   └── /practices/bystryy-vozvrat-v-balans/           ← 05 · Quick return to balance (4-7-8, 4-4-4-4, thymus)
│
├── /test-sistemy-tela/                                ← Six-question quiz
├── /about/                                            ← About the author, Olga Sankara (ProfilePage + Person)
├── /faq/                                              ← Frequently asked questions (FAQPage)
├── /contact/                                          ← Contacts and enrollment through Telegram (@OljCancara)
│
└── Service / SEO / AI endpoints
    ├── /sitemap.xml                                   ← Sitemap with 64 pages and the cover image
    ├── /robots.txt                                    ← Indexing rules
    ├── /llms.txt                                      ← Text map for AI search engines
    └── /llms-full.txt                                 ← Full texts of the materials and FAQ answers
```

The Remote MCP server (Streamable HTTP, 11 tools) listens on 127.0.0.1:8250 and is published at `https://olga.hara.center/mcp`.

## How the build works

The commands in [package.json](package.json) run Rust tools whose dependencies are locked in `Cargo.lock`. The generator prepares page data and JSON-LD. During the build, Node.js renders Svelte 5 components on the server and minifies JavaScript with Terser. The browser receives static HTML with no client-side Svelte hydration.

The builder and `olga-lint` use `memchr` to find delimiters in HTML and JSON. On x86-64 the library picks AVX2 or SSE2 SIMD instructions automatically. If your global Cargo settings use `target-cpu=native` and you need to move binaries between different x86-64 processors, build them with `RUSTFLAGS="-C target-cpu=x86-64"`.

| Rust package | Purpose |
|---|---|
| [build](scripts/build/) | Builds the pages, sitemap and `llms*.txt` files, and initializes the PostgreSQL catalog |
| [site-tools](scripts/site-tools/) | CSS processing with Lightning CSS, preview, site and file-size audits, image optimization and the PDF build |
| [ci](scripts/ci/) | Runs the checks and the local environment for end-to-end tests |
| [olga-lint](scripts/olga-lint/) | Checks SEO, GEO, E-E-A-T, YMYL and Schema.org markup |
| [geo-monitor](scripts/geo-monitor/) | Weekly link monitoring and a short report on mentions in Perplexity |
| [telegram-bot-rs](scripts/telegram-bot-rs/) | Production Telegram bot: sends the PDF, an opt-in message series and answers to questions |

The builder renders `index.html` from the [home template](scripts/build/templates/home.html) and the PostgreSQL catalog. It also generates the catalog pages, JSON-LD, the sitemap, `humans.txt`, the MCP server card and both `llms*.txt` files. Keep the generated files together with the CSS, scripts and images when publishing.

The generator overwrites the current inner pages, so edit the source data and components instead. By default the sitemap and JSON-LD use the current UTC date. To repeat a build for a specific date, run, for example, `BUILD_DATE=2026-12-14 npm run build`.

### Another domain and deployment over SSH

The site address comes from the `PUBLIC_URL` variable and defaults to `http://osancara.com`. Build a copy for another domain into a separate directory: the repository root is served as a live site, and the builder refuses to write another address there. The MCP server address does not change.

```bash
PUBLIC_URL=https://example.com npm run build -- /tmp/site
```

`npm run deploy` builds the site into `scripts/build/target/site` and sends it with `rsync` over SSH. It compares checksums and transfers only changed files. The build date is the date of the last commit, so running it again without changes transfers nothing. Files that are no longer part of the build stay on the server.

```bash
export DEPLOY_TARGET=user@host:www/example.com/
export RSYNC_RSH='ssh -i ~/.ssh/deploy_key -o IdentitiesOnly=yes'
npm run deploy -- --dry-run   # show the changes
npm run deploy                # publish
```

`npm run deploy` builds from the current PostgreSQL catalog. Checking out an earlier commit rolls back the code only. To recover earlier content, restore the corresponding catalog backup into a separate database and point the build at that copy before deploying.

The builder records the paths and checksums of course, lesson, article, initiation and practice pages in [generated-pages.json](data/generated-pages.json). Keep this file in Git together with the build output. An outdated `index.html` is deleted only if its path was in the previous manifest and its content has not changed since. If the manifest is missing or damaged, the builder skips the cleanup and creates a new list from the current pages. You can review any leftover files by hand.

The [client templates](scripts/build/templates/client/) and database supply the generated `app.js`, `tools.js`, `registration.js`, `contact-config.js`, `scripts/section-meta.js` and `scripts/lazy-media.js`. The builder and the [read-only MCP server](mcp-server/) read the PostgreSQL catalog through the same [query](mcp-server/site.sql). The build runs independently of the MCP service.

### PostgreSQL setup

For a fresh server, supply `OLGA_EDITOR_PASSWORD`, `OLGA_MCP_PASSWORD` and `OLGA_BOT_PASSWORD` from a private environment to a PostgreSQL administrator. Run [setup.sql](mcp-server/setup.sql) once. It creates the `olga` database, login roles, schemas, default permissions and search paths.

```bash
psql -X -v ON_ERROR_STOP=1 -d postgres -f mcp-server/setup.sql
```

| Role | Access in `olga` | Used by |
|---|---|---|
| `olga_editor` | Owns `catalog` | Editorial changes and `npm run db:seed` |
| `olga_mcp` | Reads `catalog` | Site and PDF builds, public bot templates and MCP |
| `olga_bot` | Owns `bot` and reads `catalog.search_documents` after the grant below | Running Telegram bot |

1. Install the project dependencies with `npm ci`. Give `npm run db:seed` the `olga_editor` connection through `DATABASE_URL`. The command creates the catalog tables from [data/catalog.sql](data/catalog.sql) and builds the search index.
2. Connect to `olga` as `olga_editor` and grant the bot access to the search table after the first seed.

   ```sql
   GRANT SELECT ON catalog.search_documents TO olga_bot;
   ```

3. The [Telegram bot](scripts/telegram-bot/README.md) runs [schema.sql](scripts/telegram-bot-rs/schema.sql) as `olga_bot` on startup. It stores subscriptions, conversation history and the polling offset in `bot.subscribers`, `bot.chat_history` and `bot.bot_state`. The bot searches `catalog` through its second search path entry.

For site commands and MCP, `DATABASE_URL` takes precedence over local connection files. On HELS, `/etc/olga/catalog.url` supplies the read connection by default. Only `npm run db:seed` uses `/etc/olga/editor.url` as its fallback. [Docker Compose](docker-compose.yml) loads the MCP reader's `DATABASE_URL` from `/etc/olga/mcp.env`. Keep connection files, credentials, backups and private messages outside the repository and web root.

### Changing the materials and the database

Edit public content in PostgreSQL. Git tracks a starter catalog and generated public pages. The static deployment excludes the SQL files. The tables below live in `catalog` on the shared server and in the active schema in a local development database.

| Material | PostgreSQL tables |
|---|---|
| Author, public Telegram contact and page introduction | `site_meta`, `author_bio`, `author_profile` |
| Programs and course pages | `courses`, `course_extras`, `format_items`, `testimonials` |
| Lessons, initiations and daily practices | `lessons`, `extra_course_lessons`, `initiations`, `daily_practices` and their guide tables |
| Frequently asked questions and redirects | `faq_items`, `legacy_redirects` |
| Articles | `articles`, ordered by `sort_order`. The sections, exercise and links are JSON columns. |
| Page titles, introductions, image descriptions, quiz, practice instructions and optional public contacts | `site_sections`, one JSON document per `name` |
| Interface, PDF, bot replies and MCP wording | `site_copy`, one plain text value per `section` and `key` |

To preview changes, edit your local development database with `psql` or a PostgreSQL editor. These queries list the editable text, page sections and articles.

```sql
SELECT section, key, value FROM site_copy ORDER BY section, key;
SELECT name FROM site_sections ORDER BY name;
SELECT slug, title FROM articles ORDER BY sort_order;
```

Keep placeholders such as `{author}`, `{genitive}` and `{telegramHandle}` intact. The display name comes from `site_meta.author_name`. The other grammatical forms are in the `author` section of `site_copy`. Update `site_meta.telegram_url` with the public profile URL. A PostgreSQL trigger updates the handle, contact mentions and course links that use that address. The guide bot URL is in `author_profile.telegram_bot_url`. The `publicContacts` row of `site_sections` holds the optional public email and social links. Only add addresses intended to appear in the generated site.

Back up the database before editing. After saving your changes, run the following commands at the repository root. On a shared server, use the editor connection for the first command and the reader for the build.

```bash
npm run db:seed
npm run build
npm run check:site
```

If `site_meta` is absent, `db:seed` initializes the current schema from the starter SQL. For an existing catalog it preserves editorial changes and refreshes `search_documents` in a transaction. PostgreSQL maintains a GIN index on the Russian full-text search vector. The build stops if required catalog data is missing. Restore a backup to recover live edits.

Rebuild the PDF with `npm run build:pdf` after changing its content. Restart MCP to load updated quiz data and tool descriptions. Rebuild and restart the [Telegram bot](scripts/telegram-bot/README.md) after changing its public replies or author contact.

### Page block order

[page-layouts.json](data/page-layouts.json) sets the block order for lessons (`lesson`), initiations (`initiation`) and practices (`practice`). It is a declarative page description language (DSL) in JSON. The builder validates the document against a [JSON Schema](data/page-layouts.schema.json), then converts block names to variants of the Rust enum `Block`. Each page type must contain every block defined for it exactly once. A typo, duplicate or omission stops the build.

To show the questions before the instructions on practice pages, move `faq` before `howTo` in the `practice` array and run `npm run build`. The builder uses the block order for the HTML, for tables of contents where they exist, and for the FAQPage and HowTo entities in JSON-LD. If a material has no questions, the FAQ block and its markup are skipped. Layout changes leave the PostgreSQL content intact. The [Svelte components](scripts/build/components/) define the markup.

### Formal verification of the builder

`npm run check:rattle` verifies 12 builder functions in six groups. The proofs cover slug validity, path uniqueness, block order and visibility, the link between the page plan and both the table of contents and JSON-LD, the choice of neighboring pages, the text truncation position and the conditions for deleting outdated files. `npm run lint -- --rattle` runs these proofs before the other tests.

The proofs need Linux on x86-64 with AVX2, Bazelisk and an installed Rattle. The ordinary `npm run build` and `npm run lint` do not need them. See [how to run the proofs and what they cover](scripts/build/verified/README.md) (in Russian).

## Checks

Use the [local development databases](#quick-start). `DATABASE_URL` points at the seeded development catalog. `TEST_DATABASE_URL` must point at a separate, disposable PostgreSQL database where the test role can create and drop temporary schemas. Keep production credentials out of the test environment.

```bash
npm test
npm run check:assets
npm run check:client
npm run test:browser
npm run test:e2e
```

`npm test` runs the Node.js tests for MCP, client code and bot compatibility. `check:assets` checks individual file limits. `check:client` checks the total size of the site's own scripts, the home page and lesson catalog styles, and the image variants. To test a single Rust package, run `cargo test --locked --manifest-path scripts/build/Cargo.toml` with the directory you need.

### Test coverage

The full report needs Node.js 26, the dependencies from `npm ci`, the `llvm-tools-preview` component for the pinned Rust version and `cargo-llvm-cov`. From the project root, run

```bash
(cd scripts/build && rustup component add llvm-tools-preview)
cargo install cargo-llvm-cov --version 0.9.4 --locked
npm run test:coverage:all
```

- `npm run test:coverage` requires 100% of lines, functions and branches in the client and MCP JavaScript. Source files that were never loaded also count. Generated minified files are not included in the report.
- `npm run test:coverage:rust` requires zero missed lines, functions and regions in every `scripts/*/Cargo.toml` package, including the Telegram bot’s Cargo build script and PostgreSQL template compiler. For a single package, add its directory name: `npm run test:coverage:rust -- build`. `cargo check-coverage` prints the table with missed lines, but its `Regions` column counts unit-test and command-line builds separately and can stay just below 100%. Regions are parts of lines, including errors returned through `?`: test an error that can happen, and use `expect` with a reason for one that cannot. Files under `tests/` are not counted.
- The [Svelte test](tests/svelte-coverage.mjs) runs in the `scripts/build` package. It renders the catalog and additional scenarios, then uses V8 data to check that every component was loaded and every tracked range of the generated server JavaScript was executed. Lines of `.svelte` markup are not counted separately.

The Rattle proofs are run separately.

### Rust tools

Run the commands below from the project root. Without an argument they process every `scripts/*` directory that has a `Cargo.toml`, in alphabetical order. After `--` you can name one directory, for example `npm run check:rust -- site-tools`. Execution stops at the first error.

| Command | What it does |
|---|---|
| `npm run check:rust` | Checks formatting, runs Clippy for all targets and checks package documentation with rustdoc. Warnings are treated as errors. |
| `npm run fmt:rust` | Reformats the sources with rustfmt and writes the changes to disk. |
| `npm run test:rust` | Runs `cargo test --locked` in each selected directory. |
| `npm run test:coverage:rust` | Checks coverage against the thresholds in [.cargo/config.toml](.cargo/config.toml). |

The general `npm run lint` command includes the Rust code checks and tests. `cargo check-clippy`, run from a package directory, applies the same rules as CI and the pre-commit hook. On top of the standard warnings, Clippy looks for leftover `dbg!`, `todo!` and `unimplemented!`.

### Accessibility of static pages

`npm run lint:a11y` checks references to elements in `aria-labelledby`, `aria-describedby`, `aria-controls` and `label[for]` on every catalog page. An empty reference, a missing or duplicate target ID, or a label for an unsuitable element is an error. The check covers the finished `index.html` files, not elements that JavaScript creates in the browser.

For a JSON report, run `npm run --silent lint:a11y -- --json`. `npm run lint:rust` runs the full page audit. Both commands build the current version of `olga-lint` when needed.

### Checking the whole project

`npm run lint` combines ESLint, Oxlint, checks of spelling and Rust dependencies, the site and CSP audit, the editorial check, the Lychee link check, tests for Node.js and all six Rust packages, and `olga-lint`. Install `lychee`, `typos`, `cargo-deny` and `cargo-machete`, and prepare the neighboring TBC project with `npm --prefix ../tbc/client ci`. On the server, `npm run lint -- --check-host` also checks the Caddy configuration and the systemd services.

The linters written in Rust can be run separately:

- `npm run lint:oxlint` looks for errors in JavaScript. The rules are in [.oxlintrc.json](.oxlintrc.json).
- `npm run lint:spelling` checks Latin-script spelling with `typos`. Transliterated words from page addresses are listed in [_typos.toml](_typos.toml).
- `npm run lint:deps` finds unused dependencies with `cargo-machete`, and vulnerable, unmaintained and yanked versions with `cargo-deny`. The settings are in [deny.toml](deny.toml).
- `npm run lint:workflows` checks GitHub Actions security with `zizmor`. It runs in CI and is not part of `npm run lint`.

`npm run lint:editorial` separately checks the finished HTML and images without network access. If TBC is located elsewhere, set `EDITORIAL_LINTER` to the path of `client/scripts/editorial/cli.mjs`. The rules and the format for confirming rights are described in `docs/editorial-lint.md` in the TBC project.

Olga's profile separately checks the 13 numbered lessons of the main course and the 17 initiation pages. Start with the findings for the home page and the author. For the full list use `npm run --silent lint:editorial -- --json`; add `--strict` to stop on warnings. An editor confirms the rights information and the visual assessment.

`npm run test:browser` starts Playwright and a local preview. If system Chrome is not available, set `CHROME_PATH` or install Chromium with `npx playwright install chromium`. The scenarios check the catalog, image types, mobile navigation, timer, quiz recalculation and registration. Opening the Telegram draft is intercepted inside the browser, so form data stays in the test. To check a separate copy of the site, set `PLAYWRIGHT_BASE_URL`, and also `PLAYWRIGHT_CANONICAL_ORIGIN` if the canonical domain differs from `http://osancara.com`.

`npm run test:e2e` includes these scenarios and uses Cargo, Caddy, OpenSSL, curl and Chrome. It starts local HTTPS on port 8443 and a separate MCP server on a free port, builds the Rust bot and checks its request and reply through a local HTTP server. External Playwright addresses are reset for the full run. To save page screenshots for comparison, set `SCREENSHOT_DIR`.

`npm run test:e2e:live` is run manually in the production environment. It checks the site at `olga.hara.center`, that `olga-telegram-bot.service` is active, and the production binary's reply to one OpenAI request. The request needs the key from `/etc/olga-telegram-bot.env`.

### Performance measurements

After `npm ci`, run the measurements from the project root. You can set `CHROME_PATH` for Chrome. Without it, the system Google Chrome or Playwright's Chromium is used.

```bash
npm run --silent benchmark > /tmp/olga-local.json
npm run --silent benchmark -- --url http://osancara.com/ --runs 5 > /tmp/olga-public.json
npm run lhci:mobile
npm run lhci:desktop
```

The first command starts a local preview and MCP on free ports. The second opens only the given home page with the catalog and loads its assets. Give the final URL, without redirects. MCP measurements are skipped in this mode.

- Chrome opens the page one run at a time in new contexts for 390×844 and 1440×900 screens. The default is five loads per profile. `--runs` accepts an integer from 1 to 50.
- Time to first byte (TTFB), first contentful paint (FCP) and the end of the `load` event are measured from the start of navigation, with no artificial network or CPU slowdown. In each context, two warm-up actions are followed by ten alternating searches and field clears. The `catalogInputToLayout` metric measures the time from the `input` event to the card visibility check in the next frame.
- Each of the three MCP tools receives 10 warm-up and 100 measured HTTP requests with the same arguments. The time includes receiving and parsing JSON-RPC. Responses and result contents are checked.
- The JSON contains the number of measurements, and the median, p95 and maximum in milliseconds. p95 is the value at position `ceil(0.95 × n)` in the sorted series. With five loads, p95 equals the maximum. Compare runs made under the same conditions.

CI keeps the `local-benchmark` report for 30 days. Scenario errors fail the check. Speed and download-size thresholds are checked separately in Lighthouse.

The [performance report](docs/PERFORMANCE_AUDIT.md) (in Russian) contains the results of the previous audit and describes the method.

## Images, PDF and monitoring

ImageMagick generates missing variants from the available master files. To work with an archive of originals and preview the new files, specify the source and output directories.

```bash
npm run optimize:images
npm run optimize:images -- /path/to/masters /path/to/generated
```

To build the PDF, install Typst and run `npm run build:pdf`. You can set the path to the executable in `TYPST_BIN`. The build updates `guides/5-ezhednevnyh-praktik.pdf`, which the bot uses. The old path in `scripts/telegram-bot/` is kept as a symbolic link. The [Telegram bot instructions](scripts/telegram-bot/README.md) (in Russian) describe how to start the service and how data is stored.

To check the monitor without external requests, run `npm run monitor -- --fixture scripts/geo-monitor/example-response.json`. For a real measurement, set `PERPLEXITY_API_KEY`. `npm run monitor -- --live` and `npm run --silent check:mentions` use a paid API. The first produces a weekly report on 15 questions; the second sends five Sonar requests and prints a Markdown table. For details, see the [monitor instructions](scripts/geo-monitor/README.md) and the [SEO and GEO strategy](docs/SEO_GEO_STRATEGY.md) (both in Russian).
