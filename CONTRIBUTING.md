# Contributing

Use Rust stable. Start with the [architecture](docs/architecture/README.md). Keep examples synthetic and remove private paths, account information, unpublished writing and media before submitting changes.

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --workspace --locked
```

For theme changes, update the theme TOML and registry together. Check long Chinese and English text, tables, code and images at 360, 390 and 1440 pixels. Include a preview and update both READMEs if CLI behavior changes. Keep tests offline and independent of social accounts.

Contributions follow the [project licenses](NOTICE.md).
