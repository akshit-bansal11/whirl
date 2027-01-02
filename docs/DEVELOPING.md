# Developing Whirl

## Tools

- Windows 10 (version 1607 or later) or 11, 64-bit.
- Rust, with `rustfmt` and `clippy`. `rust-toolchain.toml` fixes the version and selects them.
- Node 26 for `e2e/smoke.mjs` and for the website in `site/`.
- The installer needs NSIS; `installer/get-nsis.ps1` fetches it.
- `whirl-media.exe` is cross-compiled on Linux by `media-build/build.sh`. You can take the `whirl-media` artifact of a CI run instead of building it.

## Checks

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo build --locked -p whirl-convert --config 'profile.dev.package."*".opt-level=2'
cargo test --locked
bash scripts/release-test.sh
bash scripts/changes-test.sh
node scripts/readme-i18n.mjs
```

The tests of own icons run the converter, so it is built first, with optimised dependencies.

Picture, video and audio tests need `whirl-media.exe` beside the test program; CI puts it there. CI also runs `cargo deny check`, `cargo audit` and a secret scan.

## Run it

```sh
cargo run -p whirl
```

## Pull requests

CI runs on every pull request, and `ci-ok` must pass. It runs the jobs for the parts you touched. Add the label `package` to also build the installer; a change to what goes into it builds it in CI, under `ci-ok`, without the label.

## Translations of the README

The translations are `docs/readme/README.<code>.md`. Their headings, links, code blocks and pictures match `README.md`, and each starts with a stamp of the English text it was translated from. CI fails when one drifts. After updating a translation, renew its stamp:

```sh
node scripts/readme-i18n.mjs --stamp de
```

All 14 languages exist, and CI fails when one is missing. The language line in `README.md` and in each translation lists them.

## Cutting a release

For the maintainer.

1. Open a pull request titled `chore(release): X.Y.Z` that sets `version` in `Cargo.toml`, updates `Cargo.lock`, turns the Unreleased notes into `## [X.Y.Z] - YYYY-MM-DD` and updates the links at the bottom of `CHANGELOG.md`.
2. Merge it into `main` once it is green.
3. Tag that commit and push the tag:

   ```sh
   git switch main
   git pull
   git tag vX.Y.Z
   git push origin vX.Y.Z
   ```

4. Open the Release run under <https://github.com/akshit-bansal11/whirl/actions/workflows/release.yml>. It checks the tag and the changelog, runs the gate and builds the installer.
5. When the `publish` job waits, choose **Review deployments**, tick `release` and approve. It attests the files, checks `SHA256SUMS` and the attestations, creates the release and starts the website's deploy.
6. Download the installer from the release and check it: `gh attestation verify Whirl-X.Y.Z-x64-setup.exe --repo akshit-bansal11/whirl`.

The macOS files and the Linux packages (`.deb`, `.rpm`, `.tar.gz` for x64 and arm64) are built in the same run and published with the installer. The Linux ones are not signed and need no secret.

To try a build first, run the Release workflow by hand from `main`. It makes a draft release named `test-<run number>`, with no tag and no attestation, which only people with push access see.

## winget

There is no `packaging/winget` yet: its manifests need the SHA-256 of a published installer, so it comes after the first release.
