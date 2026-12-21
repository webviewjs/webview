import { createRequire } from 'node:module';
import { expect, test } from 'bun:test';

const require = createRequire(import.meta.url);
const { Application, Theme } = require('../../dist/index.js');
const { native } = require('../native/harness.ts');

test('createWebview forwards native options, webContext, and callbacks in native argument order', () => {
  const app = new Application();
  const win = app.createBrowserWindow();
  const context = app.createWebContext({ dataDirectory: '/tmp/webview-profile' });
  const navigationHandler = (url) => url.startsWith('app://');
  const newWindowHandler = (event) => event.url !== 'https://blocked.test/';
  const options = {
    url: 'app://localhost/index.html',
    width: 640,
    height: 480,
    webContext: context,
    navigationHandler,
    newWindowHandler,
  };

  const view = win.createWebview(options);
  const args = native.webview(view).createArgs;
  expect(args[0]).toEqual({ url: options.url, width: 640, height: 480 });
  expect(args[1]).toBe(context);
  expect(typeof args[2]).toBe('function');
  expect(args[3]).toBe(navigationHandler);
  expect(typeof args[4]).toBe('function');
  expect(native.window(win).navigate(view, 'app://localhost/next')).toBe(true);
  expect(native.window(win).navigate(view, 'https://external.test/')).toBe(false);
  expect(native.window(win).requestNewWindow(view, { event: 'new-window', url: 'https://blocked.test/' })).toBe(false);
});

test('createWebview supplies null defaults and returns the native Webview runtime class', () => {
  const app = new Application();
  const win = app.createBrowserWindow();
  const view = win.createWebview({ html: '<h1>hello</h1>' });

  expect(native.webview(view).createArgs).toEqual([
    { html: '<h1>hello</h1>' },
    null,
    native.webview(view).createArgs[2],
    null,
    null,
    null,
  ]);
  expect(view.constructor).toBe(require('../../dist/index.js').Webview);
});

test('createWebview passes the permission handler to native and returns its answers', () => {
  const win = new Application().createBrowserWindow();
  const asked = [];
  const permissionHandler = (permission) => {
    asked.push(permission);
    return permission === 'camera' ? 'allow' : 'deny';
  };

  const view = win.createWebview({ permissionHandler });
  const cameraResponse = native.window(win).requestPermission(view, 'camera');
  const microphoneResponse = native.window(win).requestPermission(view, 'microphone');

  expect(native.webview(view).createArgs[0]).toEqual({});
  expect(native.webview(view).createArgs[5]).toBe(permissionHandler);
  expect(cameraResponse).toBe('allow');
  expect(microphoneResponse).toBe('deny');
  expect(asked).toEqual(['camera', 'microphone']);
});

test('createWebview forwards the Windows profile name as a native option', () => {
  const win = new Application().createBrowserWindow();

  const view = win.createWebview({ profileName: 'work' });

  expect(native.webview(view).createArgs[0]).toEqual({ profileName: 'work' });
});

test('native webview events reach listeners on the returned webview instance', () => {
  const win = new Application().createBrowserWindow();
  const view = win.createWebview();
  const received = [];
  view.on('navigation', (event) => received.push(event));
  view.on('page-load', (event) => received.push(event));

  native.webview(view).emit('navigation', { url: 'app://localhost/' });
  native.webview(view).emit({ event: 'page-load', status: 'finished' });

  expect(received).toEqual([
    { event: 'navigation', url: 'app://localhost/' },
    { event: 'page-load', status: 'finished' },
  ]);
});

test('createWebview forwards the macOS first-click and creation focus options', () => {
  const win = new Application().createBrowserWindow();
  const view = win.createWebview({ acceptFirstMouse: true, focused: false });

  expect(native.webview(view).createArgs[0]).toEqual({ acceptFirstMouse: true, focused: false });
});

test('native file drag events preserve paths and webview-relative position', () => {
  const win = new Application().createBrowserWindow();
  const view = win.createWebview({ nativeFileDrop: true });
  const received = [];
  view.on('drag-drop', (event) => received.push(event));

  native.webview(view).emit('drag-drop', {
    paths: ['/tmp/report.txt', '/tmp/folder'],
    position: { x: 12, y: 34 },
  });

  expect(native.webview(view).createArgs[0]).toEqual({ nativeFileDrop: true });
  expect(received).toEqual([
    {
      event: 'drag-drop',
      paths: ['/tmp/report.txt', '/tmp/folder'],
      position: { x: 12, y: 34 },
    },
  ]);
});

test('Webview runtime theme setter calls the native method', () => {
  const view = new Application().createBrowserWindow().createWebview();

  view.setTheme(Theme.Dark);

  expect(
    native
      .webview(view)
      .calls.filter((call) => call.method === 'setTheme')
      .map((call) => call.args),
  ).toEqual([[Theme.Dark]]);
});

test('native event callback forwards error-first failures', () => {
  const view = new Application().createBrowserWindow().createWebview();
  const failure = new Error('native callback failed');
  let received: unknown;
  try {
    native.webview(view).emitError(failure);
  } catch (error) {
    received = error;
  }
  expect(received).toBe(failure);
});
