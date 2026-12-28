# Contributing

Issues and pull requests are welcome. Please open an issue first for anything large.

## Setup

You need Windows and stable Rust.

```sh
cargo run -p whirl
```

`crates/core` holds what needs no Windows and is tested on any system. `src-tauri` is the program. `crates/shell-test` runs the tray, shortcut and shutdown code on its own for CI. `installer` holds the NSIS script.

## Checks

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
```

GitHub Actions runs these on every pull request. Add the label `package` to a pull request to build the installer.

## Pull requests

- Use [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/).
- Add a test with new behaviour or a bug fix.
- Do not add a dependency without agreeing it in an issue first. A new one must have a licence that `deny.toml` allows.
- Keep logs free of content: no selected text, paths, commands or addresses.

By contributing you agree that your work is licensed under the [MIT licence](LICENSE).
