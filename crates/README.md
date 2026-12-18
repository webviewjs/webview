# Vendored Rust crates

This directory holds Rust crates that WebviewJS maintains in this repository instead of
depending on a published release.

## Tao

`crates/tao` is WebviewJS's copy of [Tao](https://github.com/tauri-apps/tao), the windowing and
event loop library under Wry. It was imported from the `dev` branch of
[webviewjs/tao](https://github.com/webviewjs/tao) at `73ab3e94` with `git subtree`, without
squashing, so `git log crates/tao` shows the full Tao history with the original commit hashes
and authors. Tao keeps its own Apache-2.0 license in `crates/tao/LICENSE`.

`packages/webview/Cargo.toml` uses it as a path dependency:

```toml
tao = { path = "../../crates/tao", features = ["rwh_06"] }
```

Tao is not a member of a Cargo workspace with the addon. It keeps its own `Cargo.toml`,
`Cargo.lock` and `rustfmt.toml`, so run Tao's checks with its manifest:

```bash
cargo test --manifest-path crates/tao/Cargo.toml
cargo fmt --manifest-path crates/tao/Cargo.toml --all -- --check
```

GitHub does not run workflows from `crates/tao/.github`. `.github/workflows/tao.yml` runs Tao's
tests and format check when files under `crates/tao` change.

### Changing Tao

Edit `crates/tao` directly and commit it like any other part of the repository. Keep Tao
changes in their own commits, separate from changes to `packages/webview`, so they are easy to
send upstream or to reapply after a conflict.

### Merging upstream Tao

Pull new upstream commits with `git subtree pull`. Do not pass `--squash`: the import kept the
full history, and mixing squashed and unsquashed pulls breaks later merges.

```bash
git switch -c chore/sync-tao main
git subtree pull --prefix=crates/tao https://github.com/tauri-apps/tao dev
```

This creates a merge commit. Its message must keep the `git-subtree-dir: crates/tao` line,
which `git subtree` uses to find earlier merges. Resolve conflicts as in any merge. Root
`.gitattributes` turns off the union merge driver for `crates/tao`, so conflicting hunks are
reported instead of combined.

After the merge, update the lock file and check both crates:

```bash
cargo update --manifest-path packages/webview/Cargo.toml -p tao
cargo test --manifest-path crates/tao/Cargo.toml
bun --filter @webviewjs/webview build
bun run test
```

Commits that still land on `webviewjs/tao` can be merged the same way by pulling its `dev`
branch instead of `tauri-apps/tao`.

### Sending changes upstream

`git subtree split` rebuilds the Tao history, including commits made in this repository, as a
branch whose root is the Tao crate. Push that branch to a Tao fork and open a pull request
from it:

```bash
ulimit -s 65520
git subtree split --prefix=crates/tao -b tao-split
git push git@github.com:<your-user>/tao.git tao-split:my-change
```

`git subtree split` walks the whole Tao history recursively and crashes with a segmentation
fault under macOS's default 8 MB shell stack, hence the `ulimit`. The split reuses the original
Tao commit hashes for history that came from Tao. Splitting the import commit alone returns
`73ab3e94`.
