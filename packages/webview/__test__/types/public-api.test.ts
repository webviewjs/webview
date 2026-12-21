import {
  Application,
  BrowserWindow,
  Notification,
  Theme,
  TrayIcon,
  WebContext,
  Webview,
  type BrowserWindowCloseEvent,
  type NotificationEventThreadsafeFunction,
  type WebviewDragEvent,
  type WebviewEventThreadsafeFunction,
  type WebviewNewWindowEvent,
  type WebviewPermissionKind,
  type WebviewPermissionResponse,
  type WebviewScriptThreadsafeFunction,
} from '../../dist/index';
import * as publicApi from '../../dist/index';

const app = new Application({ waitTime: 5, activateIgnoringOtherApps: false });
const window: BrowserWindow = app.createBrowserWindow({
  title: 'typed window',
  width: 800,
  height: 600,
  macosTitlebarTransparent: true,
  macosWindowLevel: 25,
  windowsDragAndDrop: false,
});
const context: WebContext = app.createWebContext({ dataDirectory: './profile' });
const view: Webview = window.createWebview({
  url: 'app://localhost/index.html',
  theme: Theme.Dark,
  webContext: context,
  navigationHandler: (url) => url.startsWith('app://'),
  newWindowHandler: (event: WebviewNewWindowEvent) => event.target === 'new-window',
  nativeFileDrop: true,
  acceptFirstMouse: true,
  focused: false,
  profileName: 'work',
  permissionHandler: (permission: WebviewPermissionKind): WebviewPermissionResponse =>
    permission === 'camera' ? 'allow' : 'default',
});
const canGoBack: boolean = view.canGoBack();
const canGoForward: boolean = view.canGoForward();
void canGoBack;
void canGoForward;
const tray: TrayIcon = app.createTrayIcon({ title: 'WebviewJS', tooltip: 'Open' });
const notification = new Notification('Ready', {
  persistent: true,
  actions: [{ action: 'open', title: 'Open' }],
});

app.on('ready', (event) => event.event);
app.onEvent((event) => event.event);
app.bind(null);
app.run({ interval: 16, ref: false });
app.stop();
void app.whenReady({ autoRun: false });
void app.whenReady({ interval: 16, ref: true });
void app.whenReady({ eventLoop: 'auto' });
void app.whenReady({ eventLoop: 'native', ref: false });
void app.whenReady({ eventLoop: 'timer', interval: 8 });
app.run({ eventLoop: 'timer' });
window.on('close', (event: BrowserWindowCloseEvent) => event.preventDefault());
window.on('resize', (event) => event.width);
window.registerProtocol('app', async (request) => new Response(await request.text()));
view.on('navigation', (event) => event.target);
view.on('drag-enter', (event: WebviewDragEvent) => event.paths?.join(','));
view.on('drag-over', (event) => event.position?.x);
view.on('drag-drop', (event) => event.paths?.length);
view.on('drag-leave', (event) => event.event);
window.getCursorPosition(true);
app.setDockIcon(Buffer.from('image bytes'));
app.removeDockIcon();
view.setTheme(Theme.Dark);
view.onIpcMessage((message) => message.body);
view.expose('host', {
  answer: 42,
  greet(name: string) {
    return `hello ${name}`;
  },
});
tray.on('click', (event) => event.id);
notification.on('click', (event) => event.target);
app[Symbol.dispose]();
window[Symbol.dispose]();
view[Symbol.dispose]();
context[Symbol.dispose]();
tray[Symbol.dispose]();

const eventCallback: WebviewEventThreadsafeFunction = (_error, payload) => payload.event;
const scriptCallback: WebviewScriptThreadsafeFunction = (_error, value) => value;
const notificationCallback: NotificationEventThreadsafeFunction = (_error, payload) => payload.event;
void eventCallback;
void scriptCallback;
void notificationCallback;

// @ts-expect-error autoRun:false cannot accept interval
app.whenReady({ autoRun: false, interval: 1 });
// @ts-expect-error autoRun:false cannot accept ref
app.whenReady({ autoRun: false, ref: true });
// @ts-expect-error autoRun:false cannot accept eventLoop
app.whenReady({ autoRun: false, eventLoop: 'timer' });
// @ts-expect-error eventLoop only accepts the known modes
app.whenReady({ eventLoop: 'fast' });
// @ts-expect-error unsupported native BrowserWindow option
app.createBrowserWindow({ windowsSystemBackdrop: true });
// @ts-expect-error webContext must be a native WebContext
window.createWebview({ webContext: app });
// @ts-expect-error nativeFileDrop is boolean
window.createWebview({ nativeFileDrop: 'yes' });
// @ts-expect-error permission handlers answer with a known response
window.createWebview({ permissionHandler: () => 'grant' });
window.setMacosWindowLevel(25);
// @ts-expect-error macOS window levels are numbers
app.createBrowserWindow({ macosWindowLevel: 'status' });
view.on('drag-enter', (event) => {
  const path: string | undefined = event.paths?.[0];
  const x: number | undefined = event.position?.x;
  return { path, x };
});
window.on('resize', (event) => {
  // @ts-expect-error resize widths are numbers
  const width: string = event.width;
  return width;
});
// @ts-expect-error notification images accept only a path string or Buffer
new Notification('Invalid', { image: new Uint8Array(1) });

// @ts-expect-error the native event loop integration is internal
void publicApi.NodeEventLoop;
// @ts-expect-error the native event loop integration is internal
void publicApi._NodeEventLoop;
