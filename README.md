# WebviewJS

[![CI](https://github.com/webviewjs/webview/actions/workflows/CI.yml/badge.svg?branch=main)](https://github.com/webviewjs/webview/actions/workflows/CI.yml)
[![npm](https://img.shields.io/npm/v/%40webviewjs%2Fwebview?logo=npm)](https://www.npmjs.com/package/@webviewjs/webview)
[![License](https://img.shields.io/github/license/webviewjs/webview)](https://github.com/webviewjs/webview/blob/main/LICENSE)

WebviewJS is a typed JavaScript binding for building desktop applications with the webview provided by the operating system. It connects Node.js, Bun, or Deno to native windows through N-API and the `tao` and `wry` libraries.

This repository contains the published package, its documentation site, runnable examples, and the tooling used to develop them.

> [!NOTE]
> WebviewJS includes [Tao](https://github.com/tauri-apps/tao) in [`crates/tao`](./crates/tao) and [Wry](https://github.com/tauri-apps/wry) in [`crates/wry`](./crates/wry). Both were imported with their original Git history and authorship, so their contributors are part of this repository's history. Tao retains its [Apache-2.0 license](./crates/tao/LICENSE); Wry retains its [Apache-2.0](./crates/wry/LICENSE-APACHE) or [MIT](./crates/wry/LICENSE-MIT) license. See [vendored crates](./crates/README.md) for maintenance instructions.

[Documentation](https://webview.js.org) · [npm package](https://www.npmjs.com/package/@webviewjs/webview) · [Examples](https://github.com/webviewjs/webview/tree/main/apps/examples) · [Issues](https://github.com/webviewjs/webview/issues)

![WebviewJS preview](https://github.com/webviewjs/webview/raw/main/assets/preview.webp)

## Repository

| Workspace                 | Purpose                                                        |
| ------------------------- | -------------------------------------------------------------- |
| `packages/webview`        | Published `@webviewjs/webview` native binding and CLI          |
| `packages/create-webview` | Official WebviewJS project scaffolder (`create-webview`)       |
| `apps/docs`               | Documentation site at [webview.js.org](https://webview.js.org) |
| `apps/examples`           | Runnable JavaScript examples                                   |
| `crates/tao`              | Vendored Tao windowing and event loop library                  |
| `crates/wry`              | Vendored Wry webview library                                   |

## Development

Install [Bun 1.4.2](https://bun.sh/), [Rust stable](https://www.rust-lang.org/tools/install), and [Node.js 24 or newer](https://nodejs.org/) for package tests.

```bash
bun install
bun run build
bun run test
bun run lint
bun run format:check
bun run check
```

## Working on the package

Build the native package and its TypeScript API with:

```bash
bun --filter @webviewjs/webview build
```

## Working on the docs

Start the documentation site locally with:

```bash
bun --filter @webviewjs/docs dev
```

## Examples

Build the package, then run an example with Bun:

```bash
bun --filter @webviewjs/webview build
bun apps/examples/simple.ts
```

## Project structure

```text
apps/
  docs/                 Documentation site
  examples/             Runnable examples
packages/
  webview/              @webviewjs/webview package
  create-webview/       Official WebviewJS project scaffolder
crates/
  tao/                  Tao windowing library
  wry/                  Wry webview library
```

## Contributing

Issues and pull requests are welcome. For bugs or feature requests, [open an issue](https://github.com/webviewjs/webview/issues); before contributing code, review the repository guidance in [`AGENTS.md`](./AGENTS.md).

## License

MIT for WebviewJS. See [`LICENSE`](./LICENSE) and the separate licenses in `crates/tao` and `crates/wry`.
