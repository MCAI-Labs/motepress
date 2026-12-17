# MotePress

- Read CONTRIBUTING.md before making changes. Use the three checks there and exercise affected CLI paths.
- Keep the core independent of channel APIs. Do not introduce network calls to local rendering.
- Use synthetic articles in tests. Do not commit workspace snapshots, credentials, personal media or private manuscripts.
- Changing a theme or article never authorizes a remote write. Keep draft and publish operations separate.
