# AGENTS.md

Hard rules for humans and coding agents in this repo.

- Never build, test, or run Docker, emulators or simulators on a developer's machine. GitHub Actions compiles and tests everything. Commit, push to `master`, and read the results with `gh run`.
- The main branch is `master`.
- Commit small changes with a short conventional message. No attribution lines.
- Comments are 1-2 lines and state a non-obvious constraint.
- Docs read like a competent human wrote them: direct, concrete, no marketing filler.
- Dead code is deleted. No speculative abstractions.
- Every behaviour change needs a test. A test is seen to fail once before it counts.
- An operation resolves exactly once: success, a coded failure, or a cancel. It never hangs.
- Status claims in README and docs must match what CI runs. A claim with no passing run is unverified.

## Repo invariants

- Rust (`src/`) and TypeScript (`tsx/`) expose the same API with the same semantics. A name or behaviour change updates both sides and lands with a test on each side.
- Every log call resolves exactly once. A write never resolves twice, never hangs, and never reports success before the line reached the backend.
- File-sink claims must be true of the code that runs: Android is compile-checked only, the web has no file sink and answers `ERR_LOGGING_NOT_AVAILABLE`, and no CI runner fills a disk or refuses a directory. Those failures are scripted through `FakeBackend` and `memoryBackend`.
- `tests/platform.rs` is the real-filesystem proof. Do not weaken it to a scripted backend.

## Releasing

Add a `## [X.Y.Z] - YYYY-MM-DD` entry at the top of `CHANGELOG.md` and push to `master`. The Changelog Release workflow bumps the versions, tags `vX.Y.Z`, creates the GitHub release with that entry as its notes and publishes to crates.io. Do not bump versions or push tags by hand. A crates.io version cannot be replaced, so CI must be green before the entry lands. To finish a release that stopped halfway: `gh workflow run changelog-release.yml`, or `gh workflow run publish.yml -f tag=vX.Y.Z` for an older tag.
