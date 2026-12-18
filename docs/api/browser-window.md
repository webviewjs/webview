# BrowserWindow

Represents an OS window. Created via `app.createBrowserWindow()`.

## Creation options

```ts
interface BrowserWindowOptions {
  title?: string; // default: "WebviewJS"
  width?: number; // default: 800 (physical px)
  height?: number; // default: 600 (physical px)
  x?: number; // initial left position; defaults to 0 when only y is supplied
  y?: number; // initial top position; defaults to 0 when only x is supplied
  logical?: boolean; // interpret size and position as logical pixels
  resizable?: boolean; // default: true
  visible?: boolean; // default: true
  decorations?: boolean; // default: true (title bar + border)
  transparent?: boolean; // default: false
  maximized?: boolean; // default: false
  maximizable?: boolean; // default: true
  minimizable?: boolean; // default: true
  focused?: boolean; // default: true
  alwaysOnTop?: boolean; // default: false
  alwaysOnBottom?: boolean;
  contentProtection?: boolean;
  visibleOnAllWorkspaces?: boolean;
  fullscreen?: FullscreenType; // 'Exclusive' | 'Borderless'
  menu?: MenuOptions; // per-window menu (overrides global)
  showMenu?: boolean; // show the global menu on this window
}
```

## Methods

### `createWebview(options?)`

Attach a webview to the window. Returns a [`Webview`](./webview).

```ts
win.createWebview(options?: WebviewOptions): Webview
```

Keep the returned `Webview` in application state for as long as the view is
needed. Do not rely on a discarded temporary wrapper.

Pass `options.webContext` to share browser data with other webviews. Pass
`options.navigationHandler` or `options.newWindowHandler` to synchronously
allow or reject navigation requests. See the [Webview reference](./webview).

### Window state

```ts
win.setTitle(title: string): void
win.setVisible(visible: boolean): void
win.show(): void
win.hide(): void
win.close(): void
win.setMinimized(value: boolean): void
win.setMaximized(value: boolean): void
win.setFullscreen(type: FullscreenType | null): void
win.focus(): void
win.requestRedraw(): void
```

### Window dragging

```ts
win.startDragging(): void
```

Moves the window while the primary mouse button is held, like a native title bar. Call it synchronously from an `onIpcMessage` handler that runs during the press. It throws if the window has been disposed, or on platforms that can't drag windows (Android and iOS). See the [frameless windows guide](../guides/frameless-windows) for the other dragging mechanisms and the gesture rules.

### Size & position

```ts
// Pass true for logical pixels. The default is physical pixels.
win.getInnerSize(logical?: boolean): Dimensions
win.getOuterSize(logical?: boolean): Dimensions
win.setSize(width: number, height: number, logical?: boolean): Dimensions | null
win.setMinSize(width: number, height: number, logical?: boolean): void
win.setMaxSize(width: number, height: number, logical?: boolean): void

win.getPosition(logical?: boolean): Position
win.setPosition(x: number, y: number, logical?: boolean): void
win.center(): void                               // center on current monitor

win.scaleFactor(): number                        // device-pixel ratio
```

### Cursor

```ts
win.setCursor(cursor: CursorType): void
win.setCursorVisible(visible: boolean): void
win.setCursorPosition(x: number, y: number): void   // logical px, relative to window
win.setIgnoreCursorEvents(ignore: boolean): void    // click-through (Win/macOS)
```

**`CursorType` values:**

`Default`, `Crosshair`, `Hand`, `Arrow`, `Move`, `Text`, `Wait`, `Help`, `Progress`,
`NotAllowed`, `ContextMenu`, `Cell`, `VerticalText`, `Alias`, `Copy`, `NoDrop`,
`Grab`, `Grabbing`, `ZoomIn`, `ZoomOut`,
`ResizeEast`, `ResizeNorth`, `ResizeNorthEast`, `ResizeNorthWest`,
`ResizeSouth`, `ResizeSouthEast`, `ResizeSouthWest`, `ResizeWest`,
`ResizeEastWest`, `ResizeNorthSouth`, `ResizeNorthEastSouthWest`,
`ResizeNorthWestSouthEast`, `ResizeColumn`, `ResizeRow`, `AllScroll`

### Decorations & behaviour

```ts
win.setResizable(resizable: boolean): void
win.setMinimizable(minimizable: boolean): void
win.setMaximizable(maximizable: boolean): void
win.setClosable(closable: boolean): void
win.setAlwaysOnTop(always: boolean): void
win.setAlwaysOnBottom(always: boolean): void
win.setContentProtection(enabled: boolean): void
win.setDecorations(decorated: boolean): void
win.setSkipTaskbar(skip: boolean): void         // Windows and Linux
```

### Icon & progress

```ts
win.setWindowIcon(rgba: Buffer, width: number, height: number): void
win.setProgressBar(progress: JsProgressBar): void
```

### Windows extensions

These methods call Tao's `WindowExtWindows` API on Windows and return neutral
results or do nothing on other platforms:

Creation options expose the matching native attributes:

```ts
windowsOwnerWindow?: bigint
windowsTaskbarIcon?: TrayIconImage
windowsNoRedirectionBitmap?: boolean
windowsDragAndDrop?: boolean
windowsSkipTaskbar?: boolean
windowsClassName?: string
windowsUndecoratedShadow?: boolean
```

Use the existing `menu` option instead of a raw Win32 `HMENU`.

```ts
win.setEnable(enabled: boolean): void
win.setTaskbarIcon(data: Buffer, width?: number, height?: number): void
win.removeTaskbarIcon(): void
win.setUndecoratedShadow(shadow: boolean): void
win.getNativeHandleAnyThread(): bigint
```

Taskbar icon input follows `setWindowIcon`.

### macOS creation options

```ts
macosMovableByWindowBackground?: boolean
macosTitlebarTransparent?: boolean
macosTitleHidden?: boolean
macosTitlebarHidden?: boolean
macosTitlebarButtonsHidden?: boolean
macosFullsizeContentView?: boolean
macosDisallowHidpi?: boolean
macosHasShadow?: boolean
macosWindowLevel?: number
macosTabbingIdentifier?: string
```

`macosWindowLevel` sets the native `NSWindowLevel` after `alwaysOnTop` is applied. For example, `25` selects the status bar level. Use `setMacosWindowLevel()` to change it later. Both have no effect on other platforms.

### macOS runtime extensions

```ts
win.simpleFullscreen(): boolean
win.setSimpleFullscreen(fullscreen: boolean): boolean
win.hasShadow(): boolean
win.setHasShadow(value: boolean): void
win.setMacosWindowLevel(level: number): void
win.setTabbingIdentifier(identifier: string): void
win.tabbingIdentifier(): string
win.isDocumentEdited(): boolean
win.setDocumentEdited(edited: boolean): void
```

### Linux runtime extensions

`win.getWaylandSurface()` uses Tao's raw-window-handle support and returns the
native Wayland surface pointer as a bigint, or `0n` when the window is not
using Wayland.

### iOS options and runtime extensions

Creation options use the `ios` prefix: `iosScaleFactor`,
`iosValidOrientations`, `iosPrefersHomeIndicatorHidden`,
`iosDeferredSystemGestureEdges`, and `iosPrefersStatusBarHidden`.

Runtime methods expose scale factor, valid orientations, home-indicator and
status-bar preferences, and deferred system-gesture edges through Tao's iOS
extensions.

Screen edges use a bitmask: top `1`, left `2`, bottom `4`, right `8`.

### Android runtime extensions

```ts
win.androidContentRect(): AndroidContentRect
win.androidConfig(): string
```

`androidConfig()` provides the current native configuration as a diagnostic
string. Runtime methods on unsupported platforms return neutral values or do
nothing.

`JsProgressBar`:

```ts
interface JsProgressBar {
  state?: ProgressBarState; // 'None' | 'Normal' | 'Indeterminate' | 'Paused' | 'Error'
  progress?: number; // 0-100
}
```

### Theme

```ts
win.setTheme(theme: Theme): void
```

This sets the native window theme. To change the embedded WebView2 color scheme
on Windows, call `webview.setTheme(theme)` on the `Webview` instance.

### Menu

Set `menu` in `BrowserWindowOptions` for a per-window menu. Set `showMenu` to
use the application menu. See the [Menus guide](../guides/menus).

### Custom protocols

Register a URL-scheme handler before creating the webview. Must be called before `createWebview()`.

```ts
win.registerProtocol(
  name: string,
  handler: (request: Request) =>
    Response | CustomProtocolResponse | Promise<Response | CustomProtocolResponse>
): void
```

The handler may perform asynchronous file, database, or network work. See [Custom Protocols guide](../guides/custom-protocols).

### File dialogs

```ts
win.openFileDialog(options?: FileDialogOptions): Promise<string[]>
```

```ts
interface FileDialogOptions {
  multiple?: boolean;
  title?: string;
  defaultPath?: string;
  filters?: Array<{ name: string; extensions: string[] }>;
}
```

### Monitor info

```ts
win.currentMonitor(): Monitor | null
win.primaryMonitor(): Monitor | null
win.availableMonitors(): Monitor[]
```

```ts
interface Monitor {
  name?: string;
  scaleFactor: number;
  size: Dimensions;
  position: Position;
  videoModes: VideoMode[];
}
```

### Identity

```ts
win.id(): number          // stable numeric id within this process
win.isChildWindow(): boolean
win.getNativeHandle(): bigint
```

`getNativeHandle()` returns the platform-native handle as a bigint pointer
value: HWND on Windows, NSView on macOS, XID on X11, or `wl_surface` on
Wayland. It returns `0` when no supported handle is available. Treat this as a
borrowed value and do not destroy it.

### State and geometry properties

```ts
win.width: number   // inner width in physical pixels
win.height: number  // inner height in physical pixels
win.x: number       // outer x position in physical pixels
win.y: number       // outer y position in physical pixels
win.getTitle: string

win.isFocused(): boolean
win.isVisible(): boolean
win.isDecorated(): boolean
win.isClosable(): boolean
win.isMaximizable(): boolean
win.isMinimizable(): boolean
win.isMaximized(): boolean
win.isMinimized(): boolean
win.isResizable(): boolean
```

## Window events (EventEmitter)

`BrowserWindow` extends Node's `EventEmitter`. Use the standard `.on()`,
`.once()`, `.off()` / `.removeListener()`, `.removeAllListeners()` API.

```ts
win.on('resize',      ({ width, height }) => { … })
win.on('move',        ({ x, y })          => { … })
win.on('close',       (event)             => { event.preventDefault(); win.hide(); })
win.on('focus',       ()                  => { … })
win.on('blur',        ()                  => { … })
win.on('mouse-enter', ({ x, y })          => { … })
win.on('mouse-leave', ()                  => { … })
win.on('mouse-move',  ({ x, y })          => { … })
win.on('mouse-down',  ({ x, y, button })  => { … })  // button: 0=left 1=middle 2=right
win.on('mouse-up',    ({ x, y, button })  => { … })
win.on('scroll',      ({ deltaX, deltaY })=> { … })
win.on('key-down',    ({ key, code, modifiers, isRepeat }) => { … })
win.on('key-up',      ({ key, code, modifiers, isRepeat }) => { … })
win.on('file-drop',   ({ files }) => { … })
win.on('file-hover',  ({ files }) => { … })
win.on('file-hover-cancelled', () => { … })
win.on('scale-factor-changed', ({ scaleFactor }) => { … })
win.on('theme-changed', ({ text }) => { … })
win.on('ime',         ({ text, phase }) => { … })
win.on('touch',       ({ x, y, touchId, phase }) => { … })
```

`file-hover` and `file-drop` are window-level events. A webview can opt in to
its own native file drop events with `nativeFileDrop: true`; those events are
emitted by the `Webview` instance and are not forwarded to the window. See the
[Webview native file drag-and-drop API](./webview.md#native-file-drag-and-drop).

The `close` event is cancelable. Call `event.preventDefault()` synchronously
to keep the native window, its webviews, and their browser context alive. A
close event without prevention follows the normal disposal path. The event
object's `preventDefault()` has no effect after synchronous event dispatch has
finished.

All positional values (`x`, `y`, `width`, `height`, `deltaX`, `deltaY`) are in
**physical pixels** at the current DPI. Divide by `win.scaleFactor()` to
convert to logical (CSS) pixels.

Scroll deltas from a pixel-precise input device (trackpad) are passed through
as-is; line-scroll deltas (mouse wheel) are multiplied by 20 to produce an
equivalent pixel distance.

IME phases are `enabled`, `preedit`, `commit`, or `disabled`. Touch phases are
`started`, `moved`, `ended`, or `cancelled`.

See the runnable [application events example](../../examples/application-events.mjs).

### Undecorated-window resize

Windows created with `{ decorations: false, resizable: true }` use Tao's native
platform behavior for resizing.

```ts
const win = app.createBrowserWindow({ decorations: false, resizable: true });
// Resize works without extra code.
```

## Disposal

Call `win.dispose()` for early cleanup, or use `Symbol.dispose`. Disposal is
idempotent. `win.isDisposed()` reports its state. Disposing a window also
disposes its webviews. `app.exit()` disposes every window owned by the
application.
