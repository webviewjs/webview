# Native regressions

## libuv callbacks

After building the addon, run `WEBVIEW_NATIVE_TESTS=1 bun test __test__/integration/libuv.test.ts` on any native desktop target. It requires Node.js on PATH but no GUI session. It checks the real symbol table, callback delivery, shutdown and unref behavior.

## macOS GUI regressions

Build the local addon and TypeScript API, then opt into real GUI tests:

```sh
bun --filter @webviewjs/webview build
bun --filter @webviewjs/webview test:native:macos
```

Requires a logged-in macOS desktop session, Node.js 24+ and Bun on PATH. Run
without interacting with the windows. These tests use the compiled public API
and real N-API addon, never the fake binding preload used by `runtime/` tests.
They skip unless on macOS with `WEBVIEW_NATIVE_TESTS=1`.

The parent Bun test process serves HTTP while a fresh main-thread Node or Bun
child owns AppKit. Bun children explicitly select `eventLoop: 'timer'`; the
Node children exercise native scheduling. A 25-second watchdog kills a blocked child; every child is
reaped and the server is closed, including on assertion failures. Native
resources and the application pump are explicitly disposed on normal exit.

- [Copilot CLI #5398](https://github.com/github/copilot-cli/issues/5398): adapted
  from the issue's reproduction to load `dist/index.js` locally. Uses
  `whenReady({ interval: 50, ref: false })`, localhost, inline HTML and `data:`
  navigation, page timers, HTTP fetches, IPC, JS reads and DOM mutation. Each
  page must load before another window is created or focus is requested. After
  seven seconds without input, also exercises repeated manual pumps, multiple
  windows, resize, focus and cleanup. Serving HTTP in the parent isolates server
  availability from native pump blocking in the child.
- [WebviewJS #91](https://github.com/webviewjs/webview/issues/91): checks all 16
  combinations of decorations/resizable/minimizable/shadow after webview
  creation, style mutations, explicit shadow disabling and runtime changes.
  This asserts AppKit `hasShadow` state; visual compositor appearance requires
  human inspection.

Passing on one macOS version does not establish that the macOS 26 loading stall
is resolved. Retest on the affected OS before claiming that result. These tests
do not validate Windows or Linux runtime behavior.

Known Wry 0.55.1 limitation: `data:` pages load and execute JavaScript, but their
IPC messages are discarded in Wry's macOS delegate because `http::Uri` cannot
represent opaque data URLs. The tests assert data-page timers through JavaScript
evaluation and require IPC from HTTP and inline HTML. This is separate from Tao
pump scheduling and remains unfixed by this dependency update.
