# 08 — CI, Release and Dependency Policy

The current `.github/workflows/ci.yml` is 635 bytes: `cargo test --workspace` on Ubuntu, and `pnpm install --frozen-lockfile && pnpm -r typecheck && pnpm -r build` on Node 24. It is a reasonable start and it gates almost nothing.

I could not see a run result in this session, so I cannot say whether it passes today. That is itself a gap worth closing: a README badge that is green is a claim, and the claim should be checked before it is trusted.

## What is missing from CI, in priority order

### 1. Formatting and lints

```yaml
- run: cargo fmt --all --check
- run: cargo clippy --workspace --all-targets --all-features -- -D warnings
```

Add `rustfmt.toml` only if you deviate from defaults; otherwise the default is fine. Clippy at `-D warnings` on a 75 KB codebase is a ten-minute fix now and a week later.

### 2. Editor config and toolchain pinning

- `rust-toolchain.toml` pinning the channel. The project depends on float determinism and will depend on a wasm target; an unpinned toolchain makes "works on my machine" a real class of bug, and CI using `@stable` means CI changes behaviour under you without a commit.
- `.editorconfig` (2-space TS, 4-space Rust, LF). Small, prevents noise diffs from contributors.

### 3. The wasm target check

```yaml
- run: rustup target add wasm32-unknown-unknown
- run: cargo check -p vtt-core --target wasm32-unknown-unknown
```

This is the cheapest possible enforcement of the crate's central rule (`04-architecture-hardening.md` H8) and it costs seconds. Flagged as D-4 because it adds a toolchain target.

### 4. A platform matrix for the watcher

`notify` is the one dependency whose behaviour is genuinely different per OS: inotify on Linux, FSEvents on macOS, `ReadDirectoryChangesW` on Windows. Today only Ubuntu is tested, so macOS and Windows watcher regressions are invisible until a user hits them.

```yaml
strategy:
  matrix:
    os: [ubuntu-latest, macos-latest, windows-latest]
```

Run the full `vtt-host` test suite on all three. The `live_watcher_reports_a_definition_write` test already has a 150 ms sleep and a 20-iteration poll with 300 ms timeouts, which is a tolerance designed for slow CI; expect it to need tuning on Windows, and that tuning is a real finding.

Cost: three jobs instead of one. Acceptable. Cache with `Swatinem/rust-cache` per OS.

### 5. Dependency policy

- `cargo-deny` for licences (MIT project; the current tree is MIT-compatible but a single `GPL` transitive dependency would be a real problem for a project whose pitch is openness), advisories, and duplicate versions.
- `cargo-audit` or the `deny` advisories check.
- `pnpm audit --prod` (non-blocking at first).
- **Lockfile policy**: `Cargo.lock` and `pnpm-lock.yaml` are committed. That is right for an application. Keep it.
- `pnpm install --frozen-lockfile` is already there. Good.

### 6. Supply chain

Actions are pinned to major tags (`actions/checkout@v4`). For a project that will ship binaries people run, pin to commit SHAs. It is a mechanical change and it is the difference between "a compromised action tag" being someone else's incident and yours.

### 7. The golden corpus as a required check

The corpus from `07-testing.md` should be its own visible job, so a format regression reads as "compatibility broke" rather than "some Rust test failed".

### 8. What should not block

- Coverage percentage. Report it; do not gate on it.
- Bundle size: report the player page gzipped size as a PR comment against the 150 KB target. Gate later, once a player page exists.
- Benchmarks: run on a schedule or label, never on every PR, or the noise will get them muted.

## Release engineering

Nothing here exists yet, and none of it is Phase 1. It is listed so the decisions are made before binaries exist.

### Versioning

- Semantic versioning, single source in `Cargo.toml` workspace, propagated to `package.json` by a script. Do not hand-maintain two version strings.
- `0.x` until the file format is stable. The corollary, stated plainly: **the file format is a public API.** A `0.x` project can change it, but it must bump and it must offer a migration, because files live in people's Obsidian vaults.
- `CHANGELOG.md` in keep-a-changelog format from the first tag.

### Packaging

- Tauri v2 bundles for Windows (MSI/NSIS), macOS (universal, notarised), Linux (AppImage, plus a `.deb` since the homelab audience is Linux).
- Signing: Windows code signing certificate, Apple Developer ID plus notarisation. Both cost money annually; budget ~$200/yr and note that an unsigned macOS build is a Gatekeeper wall that will lose you most Mac users on first run.
- Auto-update via the Tauri updater with a signed manifest hosted on GitHub Releases. Decide the update channel policy (stable only, until there is a reason) and whether updates are opt-in. For a local-first app, silent update is defensible; it should still be visible.

### Release process

1. Tag `vX.Y.Z` on `main`.
2. CI builds all platforms from the tag, runs the full suite plus the manual script's automatable parts.
3. Draft release with the changelog section.
4. A human reads the release notes and clicks publish. Never fully automated, because the notes are the product for an open-source project.
5. Publish the updater manifest after the assets are attached, never before.

### The two artefacts that matter more than the installer

- **The example vault.** Every release ships a vault a person can open in obsidian and in the app in one step. It is the demo, the test fixture and the onboarding all at once.
- **The `.md` release note that says what broke.** If a release changes the file format, that note is the difference between "the app ate my campaign" and "the app told me how to migrate".

## Signalling deployment

`vtt-signal` is the one server in the project. Decide before Phase 2 ends:

- Reference deployment: a Dockerfile plus a compose file, and documentation for `tailscale funnel`, which the architecture prefers.
- Public instance: if one is offered, it needs rate limiting, a peer cap, room-code rotation, logging that does not log SDP payloads, and an abuse policy. See `11-risks-decisions.md` R-6. A free public relay with no limits is a gift to whoever wants to fill your $4 VPS.
- Metrics: connection counts and room lifetimes. You cannot operate what you cannot see, and the current relay logs nothing.

## Docker

The README's headline is "no Docker". That is about the *GM experience*, and it is correct there. It does not mean no Docker in the repo: `vtt-signal` benefits from a 20-line Dockerfile, and the CI can use containers where the platform matrix gets expensive. Keep the distinction clear in the README so the pitch is not undercut by a `docker-compose.yml` in the root.
