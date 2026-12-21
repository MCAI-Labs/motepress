# MotePress

- Read CONTRIBUTING.md before making changes. Use the three checks there and exercise affected CLI paths.
- Keep the core independent of channel APIs. Do not introduce network calls to local rendering.
- Use synthetic articles in tests. Do not commit workspace snapshots, credentials, personal media or private manuscripts.
- Changing a theme or article never authorizes a remote write. Keep draft and publish operations separate.

## Desktop UI

- For changes to Desktop UI or UI-facing state, read [Desktop UI standards](docs/design/desktop-ui.md) first.
- Identify the affected workflow and reuse shared Slint components. Check resizing, keyboard, appearance and relevant async states using the applicable verification matrix.
- Report native visual and interaction evidence separately from build and CI results. Use isolated workspaces for tests that could affect articles, publication or scheduled jobs.
