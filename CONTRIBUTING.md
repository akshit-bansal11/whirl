# Contributing

Issues and pull requests are welcome.

## Before you start

- Read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md). The three programs and what each may do are deliberate.
- Open an issue for anything bigger than a fix, so the design can be agreed before the code exists.
- The [code of conduct](CODE_OF_CONDUCT.md) applies to issues, pull requests and discussions.

## Setting up

Fork the repository, clone your fork and add this one as `upstream`:

```sh
git clone https://github.com/<you>/whirl.git
cd whirl
git remote add upstream https://github.com/akshit-bansal11/whirl.git
cargo run -p whirl
```

[docs/DEVELOPING.md](docs/DEVELOPING.md) lists the tools and the checks.

## Where to start

Whirl needs no device and no account. `crates/core` (the config, the wheel's geometry and state, keys, drag rules, undo) uses nothing from Windows, and its tests run on any system. `crates/app` is plain Rust as well. `crates/convert` builds and is tested on Windows, macOS and Linux. The shell in `src-tauri` needs Windows; `crates/desktop` needs macOS or Linux.

## Making a change

1. Branch from an up-to-date `upstream/main` on your fork.
2. Add a test with new behaviour or a bug fix.
3. Run the checks in [docs/DEVELOPING.md](docs/DEVELOPING.md).
4. Add a line under **Unreleased** in [CHANGELOG.md](CHANGELOG.md) when a user would notice the change.
5. Open a pull request against `main`. Its title follows [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/) (`feat`, `fix`, `build`, `chore`, `ci`, `docs`, `style`, `refactor`, `perf`, `test`), because the squash merge makes it the commit.

## Translations

A change to `README.md` needs the same change in each file in `docs/readme`, then a new stamp: see [docs/DEVELOPING.md](docs/DEVELOPING.md#translations-of-the-readme).

## Lock files

`Cargo.lock` is committed and CI builds with it. When a `Cargo.toml` changes and you have no Rust toolchain at hand, the Lock workflow (`.github/workflows/lock.yml`) makes a new lock file on GitHub.

## Style

- `cargo fmt` and Clippy decide. Do not silence a finding to get a green run.
- Do not add a dependency without agreeing it in an issue first. Its licence must be one `deny.toml` allows.
- Keep logs free of content: no selected text, paths, commands or addresses.

## Releases

The maintainer releases. A pull request does not change the version or push a tag.

## Deliberate deviations

These differ from the maintainer's usual repository rules, on purpose:

- The changelog is written by hand, so that it says what changed for a user.
- There is no staging step. An installer has no environment to be promoted through; the approval of the `release` environment is the gate.
- The person who approves a release is also its author, because there is one maintainer.
- The installer is not code-signed. There is no certificate.

By contributing you agree that your work is licensed under the [MIT licence](LICENSE).
