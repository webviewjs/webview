# Webview

Controls the embedded browser view attached to a `BrowserWindow`. Created via `win.createWebview()`.

Keep a strong JavaScript reference to each `Webview` for its intended
lifetime. This preserves access to methods and EventEmitter listeners. The
root `Application` owns the native webview and disposes it during `app.exit()`.

## Creation options

```ts
interface WebviewOptions {
  url?: string; // URL to load on start
  html?: string; // Inline HTML to render (mutually exclusive with url)
  x?: number; // Left offset in logical pixels (child webviews only)
  y?: number; // Top offset in logical pixels (child webviews only)
  width?: number; // Width in logical pixels (child webviews only)
  height?: number; // Height in logical pixels (child webviews only)
  child?: boolean; // If true, position is relative to parent window
  enableDevtools?: boolean; // Enable DevTools
  transparent?: boolean; // Transparent background
  incognito?: boolean; // Private mode (no persistent storage)
  userAgent?: string; // Custom user-agent string
  preload?: string; // JS injected before any page script runs
  ipcName?: string; // Alias for window.ipc, for example window.bindings
  webContext?: WebContext; // Shared browser data context
  navigationHandler?: (url: string) => boolean; // allow or cancel navigation
  newWindowHandler?: (event: WebviewNewWindowEvent) => boolean; // allow or cancel new windows
  enableDragRegionHelpers?: boolean; // default: true; drag regions and window.webviewjs
  nativeFileDrop?: boolean; // default: false; receive native file/folder drops
  acceptFirstMouse?: boolean; // macOS, default: false
  focused?: boolean; // Windows and Linux, default: true
}
```

On macOS, `acceptFirstMouse: true` lets the first click on an inactive window reach the page instead of only activating the window. On Windows and Linux, `focused: false` prevents the webview from taking keyboard focus at creation. Set `focused: false` on the window as well to avoid taking focus from the frontmost application.

`nativeFileDrop` is opt-in. When enabled, Wry installs a native drag-and-drop
handler for this webview and emits `drag-enter`, `drag-over`, `drag-drop`, and
`drag-leave`. When omitted or `false`, no native webview handler is registered,
so the webview keeps its normal HTML5 drag-and-drop behavior.

> **Note on bounds:** For top-level webviews (not child), omit `x`/`y`/`width`/`height` so the webview fills the window and resizes with it automatically. Setting explicit bounds fixes the size, which causes the black-border artifact when the window is maximised.

## Navigation

```ts
webview.loadUrl(url: string): void
webview.loadHtml(html: string): void
webview.loadUrlWithHeaders(url: string, headers: HeaderData[]): void
webview.reload(): void
webview.url(): string | null          // currently displayed URL
```

`navigationHandler` runs synchronously before each navigation and new-window
request. It receives the URL and can return `false` to cancel it.

`newWindowHandler` is a synchronous guard for new-window requests. It receives
the `new-window` event payload, including the URL and any browser-provided
window size or position hints, and can return `false` to cancel. When both
guards are set, both must allow the request. Keep either callback fast and do
not return a Promise. The `navigation` or `new-window` event is still emitted
whether the request is allowed or cancelled.

Navigation events include `target: 'current'`; new-window events include
`target: 'new-window'`. This identifies the requested browsing context. Wry
does not expose the original HTML `target` attribute value.

See the runnable [navigation handler example](../../examples/navigation-handler.mjs).

## Events

`Webview` implements standard Node.js `EventEmitter` methods, including `on`,
`once`, `off`, `addListener`, `removeListener`, and `removeAllListeners`.

```js
webview.on('page-load-started', ({ url }) => {});
webview.on('page-load-finished', ({ url }) => {});
webview.on('title-changed', ({ title }) => {});
webview.on('download-started', ({ url }) => {});
webview.on('download-completed', ({ url, success }) => {});
webview.on('navigation', ({ url, target }) => {});
webview.on('new-window', ({ url, target, windowFeatures }) => {});
```

The `new-window` event observes attempts from `window.open`,
`target="_blank"`, and equivalent browser actions. It is dispatched
asynchronously, so use `newWindowHandler` or `navigationHandler` to cancel a
request. Download events are observational and do not cancel downloads.

See the runnable [webview events example](../../examples/webview-events.mjs).

### Native file drag-and-drop

```js
const webview = win.createWebview({ url: 'https://example.com', nativeFileDrop: true });

webview.on('drag-enter', ({ paths, position }) => console.log(paths, position));
webview.on('drag-over', ({ position }) => console.log(position));
webview.on('drag-drop', ({ paths, position }) => console.log(paths, position));
webview.on('drag-leave', () => console.log('Drag left webview'));
```

`drag-enter` and `drag-drop` include every file or directory path supplied by
Wry. `drag-over` includes only the current position. `drag-leave` has no paths
or position. Positions use the coordinate system reported by Wry and are
relative to the webview's top-left corner; WebviewJS does not convert them to
window or CSS coordinates. These are observational events sent
through the webview's EventEmitter; they do not run JavaScript synchronously
inside the native drag callback.

These webview events are separate from the `BrowserWindow`'s `file-hover` and
`file-drop` events. The window events continue to report drops handled by the
window-level target, such as drops over the title bar. A native webview drop is
reported on that `Webview` instance and is not re-emitted on its parent window.
See [BrowserWindow events](./browser-window.md#events) for the existing
window-level API.

With Wry 0.55.1, the handler is available on Windows, macOS, and Linux. On
Windows, Wry replaces WebView2's external file drop target while this option is
enabled; WebView2's normal HTML5 file-drop handling, including drops onto
`<input type="file">`, is not preserved. Windows ignores Wry's handler return
value. On macOS and Linux, this implementation returns `true` to Wry to consume
the native drop; Wry documents that consuming the drop prevents drops onto
`<input type="file">`. Disable `nativeFileDrop` when the page needs its normal
HTML5 file-drop behavior. This API does not resolve paths from DOM `File`
objects.

#### Manual platform verification

Run `node examples/native-file-drop.mjs` on Windows, macOS, or Linux. Drag a
file and a directory, including a multi-item selection, over the page and
confirm that `drag-enter` and `drag-drop` report all paths and webview-relative
positions, `drag-over` updates the position, and dragging outside the view emits
`drag-leave`. Then try the example with `nativeFileDrop: false` and confirm no
native webview events arrive and the page retains normal HTML5 handling. To
check compatibility, drop an item over the window title bar and confirm the
existing `BrowserWindow` `file-hover` / `file-drop` events still report it.
On Windows, also verify that file drops onto an HTML `<input>` are unavailable
while native handling is enabled.

`HeaderData`:

```ts
interface HeaderData {
  key: string;
  value?: string;
}
```

## Script execution

```ts
webview.evaluateScript(script: string): void
webview.evaluateScriptWithCallback(script: string, callback: (result: string) => void): void
```

## Cookies

```ts
webview.getCookies(url?: string): WebviewCookie[]
webview.setCookie(cookie: WebviewCookie): void
webview.deleteCookie(name: string, domain?: string, path?: string): void
webview.clearAllBrowsingData(): void
```

`WebviewCookie`:

```ts
interface WebviewCookie {
  name: string;
  value: string;
  domain?: string;
  path?: string;
  httpOnly?: boolean;
  secure?: boolean;
  sameSite?: 'strict' | 'lax' | 'none';
}
```

## Appearance

```ts
webview.setTheme(theme: Theme): void
webview.setBackgroundColor(r: number, g: number, b: number, a: number): void  // 0-255 each
```

`setTheme()` changes the embedded WebView2 color scheme on Windows. Use
`Theme.Light` or `Theme.Dark` to choose a scheme, or `Theme.System` to follow
the system setting. The installed WebView2 Runtime must be version
101.0.1210.39 or newer; an older runtime returns an error. The method is a
no-op on other platforms.

## Bounds (child webviews)

For child webviews you can reposition or resize the view at runtime:

```ts
webview.getBounds(): WebviewBounds | null
webview.setBounds(bounds: WebviewBounds): void
webview.width: number | null
webview.height: number | null
webview.x: number | null
webview.y: number | null
```

```ts
interface WebviewBounds {
  x: number;
  y: number;
  width: number;
  height: number;
}
```

## DevTools

```ts
webview.openDevtools(): void
webview.closeDevtools(): void
webview.isDevtoolsOpen(): boolean
```

## Focus

```ts
webview.focus(): void        // give keyboard focus to the webview
webview.focusParent(): void  // return focus to the parent window
```

## IPC

The page calls `window.ipc.postMessage(body)` to send a message to Node.

Node registers its handler with `webview.onIpcMessage(handler)`.

Set `ipcName: 'bindings'` to add `window.bindings` as an alias. `window.ipc` always remains available.

See [IPC guide](../guides/ipc-messaging) for a complete walkthrough.

## Drag regions

`data-webview-drag-region` starts dragging on primary-button `mousedown`. A bare attribute or `"true"` applies only to the marked element; `"deep"` includes descendants, and `"false"` opts out. Interactive elements block dragging unless marked themselves. Double-clicking an eligible region toggles maximize when the window allows it; macOS completes that toggle on `mouseup` if the pointer has not moved. `window.webviewjs.startDragging()` remains available for page-controlled drags. Both helpers are injected by default. Set `enableDragRegionHelpers: false` to turn them off. `win.startDragging()` stays available either way. See the [frameless windows guide](../guides/frameless-windows).

## `expose(name, target)`

Expose JSON static values and Node functions under a page global. Page functions always return Promises, even when the Node implementation is synchronous.

```js
webview.expose('native', {
  isCool: true,
  readFile: async (path) => readFile(path, 'utf8'),
});
```

```js
// In the page
console.log(window.native.isCool);
const text = await window.native.readFile('/tmp/example.txt');
```

Only enumerable own data properties are exposed. Getters and setters are ignored. Arguments, static values, and function results must be JSON-serializable. Cyclic structures, `BigInt`, functions as values, and `undefined` results are rejected with `SerializationError`.

The namespace must be a valid JavaScript identifier and can be exposed only once for a webview. See the runnable [expose example](../../examples/expose.mjs).

## Custom protocols

Custom protocols are registered on the **`BrowserWindow`** before `createWebview()` is called:

```js
win.registerProtocol('app', async (request) => {
  // ...
  return { statusCode: 200, body: Buffer.from('…'), mimeType: 'text/html' };
});
const webview = win.createWebview({ url: 'app://localhost/index.html' });
```

See [Custom Protocols guide](../guides/custom-protocols) for full details.

## Disposal

Call `webview.dispose()` for early cleanup, or use `Symbol.dispose`. Disposal
is idempotent. `webview.isDisposed()` reports its state. `app.exit()` also
disposes every webview created under that application.
