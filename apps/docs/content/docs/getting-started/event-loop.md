---
title: 'Event loop'
description: 'How the non-blocking native event pump works with the JavaScript runtime.'
---

The native window system has its own event queue. WebviewJS processes it by calling `app.pumpEvents()`; it does not keep a second blocking loop running beside Node.js.

## `run()` and `pumpEvents()`

`app.run()` starts pumping native events and returns immediately. Timers, I/O, and promises keep running in the JavaScript event loop.

How the pump is scheduled depends on the libuv functions exported by the host process:

- **macOS with libuv** waits in the macOS run loop just before libuv would wait for I/O. Either side can end the wait: a native event, a page message, libuv I/O, or a due timer. An idle window does not wake the process on a fixed schedule.
- **Other platforms with libuv** use a native libuv timer to run Tao's non-blocking pump every 16 ms. This does not require a JavaScript timer, but still polls the window system.
- **Hosts without the required libuv symbols** fall back to a JavaScript `setInterval` that pumps native events every 16 ms by default.

```js
app.run();
```

The default `eventLoop: 'auto'` selects the native integration based on symbols, regardless of runtime name. `'native'` requires those symbols and throws when they are missing. If a runtime exports incompatible or unimplemented libuv functions (as some Bun versions do), attempting native integration can throw or crash the process. Use `'timer'` explicitly on such runtimes:

```js
await app.whenReady({ eventLoop: 'timer', interval: 8 });
```

The interval controls the JavaScript timer cadence, not the native integration or frame rate. `app.run({ ref: false })` lets the process exit when nothing else keeps it alive, like a timer with `unref()`. Calling `run()` while the pump is already running does not restart it or update its options. Deno added Node-style timer handles in 2.8; on earlier Deno 2 releases, leave `ref` at its default because the global timer returns a number. See [Deno's timer compatibility notes](https://docs.deno.com/runtime/fundamentals/node/#use-node-globals-like-process-and-buffer).

`app.pumpEvents()` processes one non-blocking batch and returns `true` while the application is active, or `false` after shutdown. `run()` uses that result to stop pumping. Use `pumpEvents()` directly only if you are managing the cadence yourself.

`app.pumpEvents(timeoutMs)` is the waiting form that `run()` uses on macOS. It keeps dispatching native events and sleeping until a native callback has run JavaScript, Node.js has I/O ready, or `timeoutMs` passes (`Infinity` has no deadline). It blocks JavaScript while it sleeps, so call it yourself only from code that already accounts for that. Other platforms ignore the timeout.

## Readiness

The `ready` event is emitted on the first `pumpEvents()` call, or immediately before `runSync()` enters the native event loop. `whenReady()` starts the pump automatically unless `{ autoRun: false }` is passed:

```js
await app.whenReady();
const win = app.createBrowserWindow();
```

Manual mode gives the caller responsibility for pumping at least once:

```js
const ready = app.whenReady({ autoRun: false });
app.pumpEvents();
await ready;
```

With `autoRun: false`, `interval`, `ref` and `eventLoop` are invalid options because the pump is not started.

## Blocking mode

`app.runSync()` enters Tao's native event loop on the current thread and blocks JavaScript until the native loop exits. Use it only when stopping JavaScript execution during the GUI loop is acceptable. `run()` is the normal choice when the app also needs Node.js or Bun asynchronous work.

## Stop and exit

```js
app.stop(); // stop only the event pump; windows and native resources remain
app.exit(); // dispose application-owned native resources and mark the app exited
```

`stop()` is useful before taking over event pumping yourself. It does not close or dispose windows. `exit()` prevents creation of new resources; a running pump stops after its next call. See [Application lifecycle](../guides/application-lifecycle) for shutdown and window-close behavior.

On macOS, create and use `Application` on the main JavaScript thread. Do not move GUI calls to a worker thread.
