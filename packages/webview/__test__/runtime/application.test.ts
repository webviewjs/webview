import { createRequire } from 'node:module';
import { expect, jest, test } from 'bun:test';

const require = createRequire(import.meta.url);
const { Application } = require('../../dist/index.js');
const { native, binding } = require('../native/harness.ts');

function calls(application, name) {
  return native.application(application).calls.filter((call) => call.method === name);
}

test('native application events subscribe once and use isolated EventEmitters', () => {
  const first = new Application();
  const second = new Application();
  const received = [];

  first.on('ready', (event) => received.push(['first', event]));
  first.once('custom-menu-click', (event) => received.push(['once', event]));
  second.on('ready', (event) => received.push(['second', event]));
  first.on('ready', (event) => received.push(['also-first', event]));

  expect(calls(first, 'onEvent').length).toBe(1);
  expect(calls(second, 'onEvent').length).toBe(1);
  const ready = { event: 'ready' };
  const menu = { event: 'custom-menu-click', customMenuEvent: { id: 'save' } };
  native.application(first).emit(ready);
  native.application(first).emit(menu);
  native.application(first).emit(menu);
  native.application(second).emit(ready);

  expect(received).toEqual([
    ['first', ready],
    ['also-first', ready],
    ['once', menu],
    ['second', ready],
  ]);
  expect(first.listenerCount('custom-menu-click')).toBe(0);
});

test('macOS Dock icon methods are exposed on Application', () => {
  const app = new Application();
  const icon = Buffer.from('image bytes');

  app.setDockIcon(icon);
  app.removeDockIcon();

  expect(calls(app, 'setDockIcon')[0].args).toEqual([icon]);
  expect(calls(app, 'removeDockIcon').length).toBe(1);
});

test('run is idempotent, defaults to 16ms, honors ref false, and stop clears its timer', () => {
  jest.useFakeTimers();
  try {
    const setInterval = jest.spyOn(globalThis, 'setInterval');
    const app = new Application();

    app.run({ ref: false });
    app.run({ interval: 5, ref: true });
    expect(setInterval.mock.calls.length).toBe(1);
    expect(setInterval.mock.calls[0][1]).toBe(16);
    expect(setInterval.mock.results[0].value.hasRef()).toBe(false);
    expect(jest.getTimerCount()).toBe(1);

    jest.advanceTimersByTime(15);
    expect(calls(app, 'pumpEvents').length).toBe(0);
    jest.advanceTimersByTime(1);
    expect(calls(app, 'pumpEvents').length).toBe(1);

    app.stop();
    app.stop();
    expect(jest.getTimerCount()).toBe(0);
  } finally {
    jest.useRealTimers();
  }
});

test('run polls without waiting in the pump when the runtime has no libuv loop', () => {
  jest.useFakeTimers();
  try {
    const app = new Application();

    app.run();
    jest.advanceTimersByTime(16);
    app.stop();

    expect(calls(app, 'pumpEvents').map((call) => call.args)).toEqual([[undefined]]);
  } finally {
    jest.useRealTimers();
  }
});

test('run uses the requested interval and a false pump result stops polling', () => {
  jest.useFakeTimers();
  try {
    const app = new Application();
    native.application(app).setPumpResult(false);

    app.run({ interval: 24 });
    expect(jest.getTimerCount()).toBe(1);
    jest.advanceTimersByTime(23);
    expect(calls(app, 'pumpEvents').length).toBe(0);
    jest.advanceTimersByTime(1);
    expect(calls(app, 'pumpEvents').length).toBe(1);
    expect(jest.getTimerCount()).toBe(0);
  } finally {
    jest.useRealTimers();
  }
});

test('whenReady starts the default pump and resolves on the ready event', async () => {
  jest.useFakeTimers();
  try {
    const app = new Application();
    const ready = app.whenReady();

    expect(jest.getTimerCount()).toBe(1);
    jest.advanceTimersByTime(15);
    native.application(app).emit('ready');
    await ready;
    expect(app.isReady()).toBe(true);
    app.stop();
  } finally {
    jest.useRealTimers();
  }
});

test('whenReady resolves asynchronously when already ready and supports manual pumping', async () => {
  jest.useFakeTimers();
  try {
    const readyApp = new Application();
    native.application(readyApp).setReady();
    let resolved = false;
    const alreadyReady = readyApp.whenReady();
    alreadyReady.then(() => {
      resolved = true;
    });
    expect(resolved).toBe(false);
    await alreadyReady;
    expect(jest.getTimerCount()).toBe(1);

    readyApp.stop();
    const manualApp = new Application();
    const manualReady = manualApp.whenReady({ autoRun: false });
    expect(jest.getTimerCount()).toBe(0);
    native.application(manualApp).emit('ready');
    await manualReady;
    expect(() => manualApp.whenReady({ autoRun: false, interval: 10 })).toThrow(TypeError);
    expect(() => manualApp.whenReady({ autoRun: false, ref: false })).toThrow(TypeError);
    expect(() => manualApp.whenReady({ autoRun: false, eventLoop: 'timer' })).toThrow(TypeError);
  } finally {
    jest.useRealTimers();
  }
});

test('whenReady eventLoop picks the timer, rejects native without symbols and rejects unknown modes', () => {
  jest.useFakeTimers();
  try {
    const timerApp = new Application();
    void timerApp.whenReady({ eventLoop: 'timer', interval: 5 });
    jest.advanceTimersByTime(5);
    expect(calls(timerApp, 'pumpEvents').length).toBe(1);
    timerApp.stop();

    const nativeApp = new Application();
    expect(() => nativeApp.whenReady({ eventLoop: 'native' })).toThrow(
      'Native event loop integration is not available',
    );
    expect(() => nativeApp.whenReady({ eventLoop: 'fast' })).toThrow(TypeError);
    expect(jest.getTimerCount()).toBe(0);
  } finally {
    jest.useRealTimers();
  }
});

test('auto trusts libuv symbol support even in the Bun test runtime', async () => {
  jest.useFakeTimers();
  const NativeLoop = binding._NodeEventLoop;
  NativeLoop.supported = true;
  const app = new Application();
  try {
    const ready = app.whenReady({ ref: false });
    expect(NativeLoop.instances.length).toBe(1);
    const loop = NativeLoop.instances[0];
    expect(loop.keepAlive).toBe(false);
    expect(jest.getTimerCount()).toBe(0);
    loop.pump(0);
    expect(calls(app, 'pumpEvents').map((call) => call.args)).toEqual([[0]]);
    native.application(app).emit('ready');
    await ready;
    app.stop();
    expect(loop.closed).toBe(true);

    // An explicit timer bypasses the native constructor even when libuv is available.
    app.run({ eventLoop: 'timer', interval: 5 });
    expect(NativeLoop.instances.length).toBe(1);
    expect(jest.getTimerCount()).toBe(1);
  } finally {
    app.stop();
    NativeLoop.supported = false;
    NativeLoop.instances.length = 0;
    jest.useRealTimers();
  }
});

test('legacy onEvent and bind update one callback alongside EventEmitter listeners', () => {
  const app = new Application();
  const received = [];
  app.on('ready', (event) => received.push(['emitter', event]));
  app.onEvent((event) => received.push(['old', event]));
  app.bind((event) => received.push(['bind', event]));
  native.application(app).emit('ready');
  app.onEvent(null);
  native.application(app).emit('ready');

  expect(received.map(([kind]) => kind)).toEqual(['emitter', 'bind', 'emitter']);
  expect(calls(app, 'onEvent').length).toBe(1);
});

test('Application Symbol.dispose exits the native application', () => {
  const app = new Application();
  app[Symbol.dispose]();
  expect(calls(app, 'exit').length).toBe(1);
  expect(native.application(app).exited).toBe(true);
});
