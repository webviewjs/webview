# Application

The root object that owns the event loop and all windows.

```js
import { Application } from '@webviewjs/webview';
const app = new Application();
```

## Constructor

```ts
new Application(options?: ApplicationOptions)
```

`controlFlow`, `waitTime`, and `exitCode` do not configure the event pump. On macOS, set `activateIgnoringOtherApps: false` to prevent the application from activating itself and taking focus from the frontmost application when the event loop starts. It defaults to `true` and has no effect on other platforms.

## Methods

### `run(options?)`

Start the event pump. Calls `pumpEvents()` on a `setInterval` and returns immediately.

```ts
app.run(options?: { interval?: number; ref?: boolean }): void
```

| Option     | Default | Description                                     |
| ---------- | ------- | ----------------------------------------------- |
| `interval` | `16`    | Pump interval in ms                             |
| `ref`      | `true`  | If `false` the timer won't prevent process exit |

### `runSync()`

Run Tao's native event loop on the current thread and block JavaScript until the application exits.

```ts
app.runSync(): void
```

Use this only when you want the GUI loop to own the thread. In Node.js apps, `run()` is usually the safer default because it keeps the JS event loop available.

### `stop()`

Clear the pump interval. The app object and windows remain valid.

```ts
app.stop(): void
```

### `exit()`

Stop the pump, hide all tracked windows, and mark the application as exited. Subsequent `pumpEvents()` calls return `false`.

```ts
app.exit(): void
```

### `setDockIcon(icon)` / `removeDockIcon()`

On macOS, `setDockIcon()` uses the supplied encoded image bytes as the app's Dock icon. Pass an image buffer that macOS can decode; invalid or empty image data throws an error. `removeDockIcon()` restores the app's original icon. Both methods are no-ops on other platforms.

```ts
app.setDockIcon(icon: Buffer): void
app.removeDockIcon(): void
```

### `pumpEvents()`

Process one batch of OS events without blocking. Returns `true` while alive, `false` when the app should exit. Normally called automatically by `run()`.

```ts
app.pumpEvents(): boolean
```

### `whenReady(options?)`

Resolve when wry emits its first native `resumed()` lifecycle callback.
`whenReady()` starts the event pump by default:

```js
app.whenReady().then(() => {
  const window = app.createBrowserWindow();
  window.createWebview({ url: 'https://example.com' });
});
```

```ts
type ApplicationWhenReadyOptions =
  | { autoRun?: true; interval?: number; ref?: boolean }
  | { autoRun: false; interval?: never; ref?: never };

app.whenReady(options?: ApplicationWhenReadyOptions): Promise<void>
app.isReady(): boolean
```

`autoRun` defaults to `true`; `interval` and `ref` are forwarded to `run()`.
Use `{ autoRun: false }` when manually calling `run()` or `pumpEvents()`.
Manual mode rejects `interval` and `ref` because no implicit timer is created.
Calls made after readiness still resolve asynchronously.

## Application events

`Application` implements the standard Node.js `EventEmitter` API. Prefer this
interface for new Node.js code:

```js
app.on('window-close-requested', (event) => {
  console.log('window close requested', event);
});

app.on('application-close-requested', () => {
  app.exit();
});

app.on('custom-menu-click', ({ customMenuEvent }) => {
  console.log(customMenuEvent.id, customMenuEvent.windowId);
});
```

| Event                         | Fired when                                                                |
| ----------------------------- | ------------------------------------------------------------------------- |
| `window-close-requested`      | A user requests a window close after the window's `close` event allows it |
| `application-close-requested` | The last window has been closed                                           |
| `custom-menu-click`           | A custom menu item is selected                                            |
| `ready`                       | The native event loop is ready                                            |

The usual `on`, `once`, `off`, `addListener`, `removeListener`,
`removeAllListeners`, `listenerCount`, `listeners`, `rawListeners`, `emit`, and
`eventNames` methods are available. Listener-registration and removal methods
are chainable.

See the runnable [application events example](../../examples/application-events.mjs).

### Legacy `onEvent(handler)` / `bind(handler)`

Register a callback for application-level events. Both names are equivalent aliases.

```ts
app.onEvent(handler: (event: ApplicationEvent) => void): void
```

`ApplicationEvent`:

```ts
interface ApplicationEvent {
  event: string; // e.g. "application-close-requested"
  customMenuEvent?: { id: string; windowId: number };
}
```

`WebviewApplicationEvent` remains exported for native enum compatibility, but
event payloads use these stable string names:

| Event name                    | Fired when                                               |
| ----------------------------- | -------------------------------------------------------- |
| `window-close-requested`      | A window's `close` event allows the OS close request     |
| `application-close-requested` | The last window was closed                               |
| `custom-menu-click`           | A custom menu item was clicked; see `customMenuEvent.id` |
| `ready`                       | The native event loop emitted its first resume event     |

### `createBrowserWindow(options?)`

Create and return a new [`BrowserWindow`](./browser-window).

```ts
app.createBrowserWindow(options?: BrowserWindowOptions): BrowserWindow
```

### `createChildBrowserWindow(options?)`

Create a child/popup window. The webview fills a precise region inside the parent rather than the whole window.

```ts
app.createChildBrowserWindow(options?: BrowserWindowOptions): BrowserWindow
```

### `createWebContext(options?)`

Create an isolated browser-data context that can be shared by multiple webviews.

```ts
app.createWebContext(options?: WebContextOptions): WebContext
```

Create contexts through the application rather than with `new WebContext()`.
See the [WebContext reference](./web-context).

### `setMenu(options?)`

Set the global application menu. Pass `null` to remove it.

```ts
app.setMenu(options?: MenuOptions): void
```

See [Menus guide](../guides/menus) for the full options shape.

This API remains supported. Match the stable string event name directly:

```js
app.onEvent((event) => {
  if (event.event === 'application-close-requested') {
    app.exit();
  }
});
```

### `Symbol.dispose`

`Application` implements the TC39 Explicit Resource Management protocol. Use `using` to guarantee cleanup:

```js
{
  using app = new Application();
  // …
} // app.exit() called automatically
```

### Root-owned disposal

Resources created through an application are owned by that application.
`app.exit()`, `Symbol.dispose`, and application finalization dispose tray
icons, webviews, windows, web contexts, menus, and callbacks. Cleanup is
idempotent. Retained resource wrappers report `isDisposed() === true` and
reject subsequent method calls. Creating new resources after exit also fails.
