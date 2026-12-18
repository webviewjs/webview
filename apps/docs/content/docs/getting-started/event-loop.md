---
title: 'Event loop'
description: 'How the non-blocking native event pump works with the JavaScript runtime.'
---

The native window system has its own event queue. WebviewJS processes it by calling `app.pumpEvents()`; it does not keep a second blocking loop running beside Node.js.

## `run()` and `pumpEvents()`

`app.run()` starts pumping native events and returns immediately. Timers, I/O, and promises keep running in the JavaScript event loop.

How the pump is scheduled depends on the runtime and platform:

- **Node.js on macOS** pumps from Node's own event loop. Just before Node would wait for I/O, WebviewJS waits in the macOS run loop instead, with Node's next timer as the deadline. Either side can end the wait: a native event, a page message, Node I/O, or a due timer. An idle window does not wake the process on a fixed schedule.
- **Everywhere else** (Bun, Deno, Windows and Linux), `run()` starts a JavaScript `setInterval` that pumps native events every 16 ms by default.

```js
app.run({ interval: 16 }); // timer fallback: about 60 event-pump calls per second
```

The `eventLoop` option overrides that choice. The default, `'auto'`, behaves as described above. `'native'` requires the Node.js integration and throws where it is unavailable. `'timer'` always uses the timer, even on macOS under Node.js:

```js
await app.whenReady({ eventLoop: 'timer', interval: 8 });
```

The interval is a polling cadence for the timer fallback, not a frame-rate guarantee, and it is ignored when the pump runs from Node's event loop. `app.run({ ref: false })` lets the process exit when nothing else keeps it alive, like a timer with `unref()`. Calling `run()` while the pump is already running does not restart it or update its options. Deno added Node-style timer handles in 2.8; on earlier Deno 2 releases, leave `ref` at its default because the global timer returns a number. See [Deno's timer compatibility notes](https://docs.deno.com/runtime/fundamentals/node/#use-node-globals-like-process-and-buffer).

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
