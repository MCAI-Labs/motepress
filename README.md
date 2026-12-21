# MotePress

[简体中文](README.zh-CN.md) · [Architecture](docs/architecture/README.md) · [Roadmap](ROADMAP.md) · [MCAI Labs](https://www.mcai-labs.com/)

**One Markdown file, five offline editions.** MotePress is a local-first Rust toolkit for writers who want to keep their source, images and styling separate. Use the same article for a technical deep dive, a personal letter or a visual explainer.

![Five MotePress themes rendering the same Rust lesson](docs/images/themes.png)

For articles that already show the author under the WeChat title, run `cargo run --locked -- draft examples/paper-letter.md --native-author --avatar examples/diamond.png`. The portrait header keeps the brand and issue. Emphasis follows the reader’s text color. [Open the synthetic HTML preview](docs/previews/paper-letter.html).

Run `python3 tools/verify/desktop_restart.py EXE WORKSPACE LIBRARY` against three offline fixtures to check ten native process launches and 100 tab switches. The runner uses fresh outputs and carries only navigation state across launches.

Open a throwaway copy with `motepress-desktop --profile desktop.json --sandbox`, or replace `--sandbox` with `--read-only` to view and copy Markdown. Both modes omit account actions, background controls and saved workspace history.

**v0.8.92** Desktop sidebar groups can expand or collapse with a click, Enter or Space. A collapsed group that contains the current page keeps a visible marker. Desktop restores pinned tabs, selections and reading positions. Search a selection with a literal or regex, edit whole lines and follow code lines or wrapped table rows in the phone preview. The native editor now formats Markdown selections, highlights source lines and synchronizes scrolling with the phone preview. Browse saved reports or rebuild them locally, compare equal date windows and review gaps by endpoint. Offline export example: `motepress-desktop --drafts COPIES --export-report 2026-01-01 7 rebuilt`. Explore article trends, compare articles at the same age and review coverage and unusual changes in local reports. [Desktop](apps/desktop/README.md) · Official WeChat analytics without Chrome. Run `motepress-desktop --collect-daily --workspace ROOT --drafts COPIES --stats-account ALIAS --stats-days 7` on macOS. ALIAS names Keychain entries, never a credential. SQLite stores official daily data separately from imported legacy snapshots. Local Markdown and CSV exports cover 1, 7 and 30 days. The optional 09:00 agent is independent of verification. Home shows official dated metrics. Account diagnostics include read-only permission checks and bounded gap repair during sync. Task Center shows agent health and verification status. New macOS agents check for missed runs at login and every 30 minutes. Retirement of the old collector is explicit and requires successful verification.

**v0.8.22** [Standalone Desktop](apps/desktop/README.md) · Local article library, configurable autosave, workspace alerts and optional macOS notifications. Web Studio remains available in maintenance mode.

**v0.8.21** [Background collection](apps/desktop/README.md) · Optional macOS LaunchAgent updates reading history and daily reports while Desktop is closed.

**v0.8.20** [Desktop daily reports](apps/desktop/README.md) · Local reading history, per-article charts and Markdown reports by Beijing date. Changes compare the first and last readings observed that day.

**v0.8.19** [Desktop overview](apps/desktop/README.md) · Latest verification reports and opt-in, read-only WeChat homepage counters for confirmed publications. See `motepress verify metrics <ID>`.

**v0.8.18** [macOS Desktop](apps/desktop/README.md) · Explicit Apple Events usage description, signed automation entitlements and a separate first-run permission timeout.

**v0.8.13–v0.8.17** [Verification and calendar](docs/platforms/wechat-verify.md) · Check Chrome readiness and compare one reservation on demand. Desktop can register a separate macOS check for a confirmed handoff. Stale account home pages may refresh once. No WeChat reservation changes.

**v0.8.10–v0.8.12** [Publication checks](docs/platforms/wechat-verify.md) · Match individual WeChat records, check dynamic source links and recheck completed jobs from Desktop. Notification counts and confirmed delivery are reported separately.

**v0.8.9** [Desktop writing desk](apps/desktop/README.md) · Search your library, create or duplicate local drafts, edit metadata and Markdown, and export five offline editions. The macOS bundle includes a WebKit viewer for phone layouts and WeChat simulation. Use the media library to pick covers and insert images, restore a local revision or rehearse WeChat draft sync offline. Online drafts require explicit configuration and confirmation. The grouped dashboard includes local handoffs, reviewed WeChat/GitHub/Zola generations, rollback, workspace checks and saved preferences. Handoffs never submit a booking or start a job.

**v0.8.0** [Desktop](apps/desktop/README.md) · Open a live local workspace with a five-second background refresh, stale-data warnings and a native macOS icon. Markdown copies stay separate from Web Studio and verification jobs.

**v0.7.9** [Desktop prototype](apps/desktop/README.md) · Open a standalone Rust + Slint window for covers, a Beijing-time calendar, verification records and side-by-side Markdown editing. Changes stay in local copies. Web Studio remains available.

**v0.7.8** [Studio editor](apps/studio/README.md) · Use `--desk` to edit local copies, recover versions, preview five themes, prepare a schedule handoff and review local channel changes. WeChat draft updates require separate configuration and confirmation.

**v0.7.1** [Live read-only Studio](apps/studio/README.md) · Point `--workspace` at your verification directory, optionally use `--library` for local previews and `--chrome-home` on macOS for visible WeChat appointments. Visible dashboards refresh every 15 seconds.

**v0.7.0** [MotePress Studio](apps/studio/README.md) · Open your local schedule, previews, verification reports and channel exports with `cargo run --locked -p motepress-studio -- --workspace .motepress`. Read-only, loopback only.

**v0.6.5** [Local channel exports](docs/platforms/channels.md) · Run `cargo run --locked -- build WX-001 --config examples/WX-001.channels.json --all` for private WeChat previews, a GitHub lesson and Zola content. Review file changes before switching local versions. No uploads or remote writes.

**v0.5.4** [Post-publication checks](docs/platforms/wechat-verify.md) · Register a local check with `motepress verify schedule WX-001 --article examples/paper-letter.md --after 5m` after planning. Run `verify due` from a scheduler. Reports separate publication, delivery evidence and simulated mobile screenshots.

**v0.4.3** [WeChat scheduling assistant](docs/platforms/wechat-schedule.md) · Prepare local plans, check revisions, help fill notification settings and inspect existing reservations. Submission and remote cancellation remain manual.

**v0.3.6** [WeChat link checks](docs/platforms/wechat-batch.md#links) distinguish retained anchors, copyable text and missing destinations. WeChat drafts include a visible fallback for external web links.

**v0.3.5** [Batch sync and verification reports](docs/platforms/wechat-batch.md) · Run `cargo run --locked -- batch examples/wechat-batch.json` offline. Check remote drafts explicitly, then apply reviewed changes. Transient reads have bounded retries. Writes are never automatically repeated.

**v0.3.4** Run `cargo run --locked -- draft examples/wechat.md --mobile` and open the offline `*.mobile.html` file in `.motepress/previews`. Compare light and dark simulations at 360, 390 and 430 CSS pixels. Check the actual draft in WeChat before publishing.

**v0.3.3** pairs [receipt-backed draft updates and a Chrome helper](docs/platforms/wechat-sync.md). Run `cargo run --locked -- draft examples/wechat.md --preferences examples/wechat-preferences.json --handoff --creation-source ai` to prepare a local task. The helper works inside the visible editor. Review agreements and save in WeChat.

**v0.2.2** adds a [local author profile](docs/platforms/wechat.md#paper-letter). Paper Letter puts a 48 px round portrait beside the byline. [Synthetic preview](docs/images/paper-letter.png).

**v0.2.1** adds [WeChat draft review](docs/platforms/wechat.md). Try `cargo run --locked -- draft examples/wechat.md --creation-source ai --comments all` offline. Each preview includes a separate editorial checklist. Use `--save` for new drafts or `--review` for a receipt-backed read. Use `--review --apply-comments` for comment-only updates. No publishing or mass messaging.

## Try a first article

Use a current Rust stable toolchain with Cargo and Git. The first build downloads dependencies.

```sh
git clone https://github.com/MCAI-Labs/motepress.git
cd motepress
cargo build --locked
cargo run --locked -- themes
cargo run --locked -- validate examples/first-frame.md
cargo run --locked -- import examples/first-frame.md
cargo run --locked -- preview RS-DEMO --theme paper-letter
```

Open `.motepress/previews/RS-DEMO-paper-letter.html` in a browser. Try the same [example](examples/first-frame.md) with a different theme. For a single conversion, skip import entirely.

```sh
cargo run --locked -- preview examples/first-frame.md --theme terminal-night -o demo.html
```

Install the executable locally with `cargo install --locked --path apps/cli`. Run `motepress --help` for options.

| Theme ID | Designed for |
| --- | --- |
| `blue-lab` (default) | Project notes with navy headings and orange accents |
| `paper-letter` | Long reads with warm paper and serif text |
| `terminal-night` | Code walkthroughs with a dark palette |
| `jade-minimal` | Tutorials with generous spacing |
| `comic-story` | Short explainers with bold panels |

## Write and revisit

An optional YAML header accepts `id`, `title`, `author`, `language`, `tags` and `cover`. Otherwise, a leading H1 supplies the title and the filename stem supplies the ID. IDs allow 1–80 letters, numbers, hyphens and underscores. Use `import file.md --id AI-001 --author "Author"` to override the ID and byline.

- Markdown supports tables, task lists, quotes, links and fenced code. Use absolute HTTP(S) links, email links or fragments. Raw HTML is rejected.
- Keep JPEG, PNG, GIF or WebP files under the article directory, up to 10 MiB each. The loader checks file signatures, not full image integrity. Local images, including a cover, are embedded. Remote images are rejected. Share the HTML only if you can share all embedded media.
- `validate` checks without writing. `import` creates `.motepress/articles/<id>.json`. After editing the source, reimport with `--replace` to refresh that snapshot. An ID reads the snapshot, a path ending in `.md` or `.markdown` reads the current file.
- Generated previews are replaceable. A custom `-o file.html` must be new. Use `--workspace ./private-notes` to change the local folder. Keep it out of Git. Treat source folders and snapshots as trusted local files.

## Build on MotePress

[Workspace map and design](docs/architecture/README.md) · [Channel boundaries](docs/platforms/README.md) · [Contributing](CONTRIBUTING.md)

Code, theme definitions and code examples are licensed under [Apache-2.0](LICENSE). Original documentation and tutorial prose are [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). See [attribution](NOTICE.md).

### Paper Letter tutorial footer

When the source page provides the tutorial, code and lab, place `[[tutorial]]` in its own final paragraph before the optional `[[signature]]`. Set the HTTPS article URL with `--source` or the batch item’s `source`. Remove duplicate manual links. Other external links keep their copyable fallback. [Synthetic WeChat preview](docs/previews/tutorial.html)

Desktop lists component drift. [Offline macOS maintenance](apps/desktop/README.md#macos-离线组件维护) checks identities and supports explicit, digest-pinned installs with rollback.

Use Ctrl+M to jump to paired delimiters and Ctrl+J for fenced selections. Browse saved versions and search local drafts by text, folder or favorite.

Check image references, share bounded style presets as JSON, review a local draft checklist and compare visible changes before updating an existing draft.

Review an exported generation against a fresh main checkout. Push only a new review branch after explicit confirmation. Build a minimal Zola preview and query workflow and deployment status by exact SHA.

Use separate account presets, opt into verified daily snapshots while the desktop is running, and migrate to an unbound workspace. The macOS updater consumes only a pre-approved local build.

Desktop RC covers bounded thumbnail reuse, long documents and portable workspace selection. The macOS [package check](apps/desktop/macos/verify-package.sh) runs offline against synthetic inputs.
