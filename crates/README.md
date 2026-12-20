# Vendored Rust crates

WebviewJS maintains these crates in this repository instead of depending on published releases. Both were imported using unsquashed Git subtrees, with the upstream Git history, commit hashes, authorship and licenses intact.

| Directory       | Upstream                                                            | Initial import                                                                                                      | License                                                        |
| --------------- | ------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------- |
| [`tao/`](./tao) | [Tao](https://github.com/tauri-apps/tao) (windowing and event loop) | [`73ab3e94`](https://github.com/webviewjs/tao/commit/73ab3e94986f045ad379faee9b2560bffd84012c) from `webviewjs/tao` | [Apache-2.0](./tao/LICENSE)                                    |
| [`wry/`](./wry) | [Wry](https://github.com/tauri-apps/wry) (webview rendering)        | [`wry-v0.55.1`](https://github.com/tauri-apps/wry/tree/wry-v0.55.1), commit `a5bf203a`                              | [Apache-2.0](./wry/LICENSE-APACHE) or [MIT](./wry/LICENSE-MIT) |

The Wry import matches the version the addon already used. The addon links both crates through path dependencies in `packages/webview/Cargo.toml`:

```toml
tao = { path = "../../crates/tao", features = ["rwh_06"] }
wry = { path = "../../crates/wry", features = ["devtools", "fullscreen", "linux-body", "protocol", "transparent"] }
```

## Checks

Neither crate is a member of a Cargo workspace with the addon. Each keeps its own manifest, lock file and rustfmt settings. Wry's examples and tests still use its upstream development dependencies.

```bash
cargo test --locked --manifest-path crates/tao/Cargo.toml
cargo fmt --manifest-path crates/tao/Cargo.toml --all -- --check

cargo test --locked --manifest-path crates/wry/Cargo.toml --lib --all-features
cargo fmt --manifest-path crates/wry/Cargo.toml --all -- --check
```

GitHub does not run workflows nested under `crates/tao/.github` or `crates/wry/.github`. The repository's `.github/workflows/tao.yml` and `.github/workflows/wry.yml` cover their tests and formatting.

## Editing a crate

Edit the crate directly and commit it like any other part of the repository. Keep changes to each vendored crate in separate commits from changes to the addon. This makes it easier to send changes upstream and resolve subtree merge conflicts.

## Merging upstream

Use `git subtree pull` without `--squash`. Mixing squashed and unsquashed imports breaks future merges.

```bash
git switch -c chore/sync-tao main
git subtree pull --prefix=crates/tao https://github.com/tauri-apps/tao dev
```

For Wry, choose a release tag or a reviewed upstream commit on `dev`. Review its changelog, especially breaking changes to features and platform dependencies, before updating.

```bash
git switch -c chore/sync-wry main
git subtree pull --prefix=crates/wry https://github.com/tauri-apps/wry <tag-or-branch>
```

Preserve the `git-subtree-dir` trailer in the merge commit. Root `.gitattributes` disables the union merge driver for both crates so conflicting hunks are reported instead of concatenated.

After syncing, update the relevant lock file and run the crate and addon checks:

```bash
cargo update --manifest-path packages/webview/Cargo.toml -p tao
cargo update --manifest-path packages/webview/Cargo.toml -p wry
cargo check --locked --manifest-path packages/webview/Cargo.toml
bun --filter @webviewjs/webview build
bun run test
```

Update only the dependency that was synced. Re-run the standalone crate checks above. Commits on `webviewjs/tao` can still be merged by pulling its `dev` branch instead of `tauri-apps/tao`.

## Sending changes upstream

`git subtree split` rebuilds the history for the chosen subtree, including commits made in this repository, into a branch where that crate is at the root. Push that branch to your fork and open a pull request.

```bash
ulimit -s 65520
git subtree split --prefix=crates/tao -b tao-split
git subtree split --prefix=crates/wry -b wry-split
```

The larger stack limit avoids a segmentation fault while walking the full history on macOS. Subtree splits reuse upstream commit hashes. Splitting the import commits alone returns `73ab3e94` for Tao and `a5bf203a` for Wry.
