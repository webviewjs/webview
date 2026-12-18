// Real addon only: this child must run on the AppKit main thread, outside bun:test.
// It keeps the default `ref: true`, so the process only exits once every pump has released its
// native handles.
import { readdirSync } from 'node:fs';
import { createRequire } from 'node:module';
import { setTimeout as delay } from 'node:timers/promises';

const require = createRequire(import.meta.url);
const { Application } = require('../../../dist/index.js');
// Bun has no libuv loop to attach to, so only Node.js can require the native integration.
const eventLoop = process.versions.bun ? 'auto' : 'native';

function check(value, message) {
  if (!value) throw new Error(message);
}

async function until(predicate, message) {
  const deadline = Date.now() + 5000;
  while (!predicate()) {
    check(Date.now() < deadline, message);
    await delay(10);
  }
}

function openFileDescriptors() {
  return readdirSync('/dev/fd').length;
}

/** Creates an application that records its pumps, whether one could wait and the last result. */
async function createApplication() {
  const app = new Application();
  const stats = { pumps: 0, waited: false, active: true };
  const pumpEvents = app.pumpEvents;
  app.pumpEvents = (timeoutMs) => {
    stats.pumps++;
    if (timeoutMs !== undefined) stats.waited = true;
    stats.active = pumpEvents.call(app, timeoutMs);
    return stats.active;
  };
  await app.whenReady({ eventLoop });
  return { app, stats };
}

/** Opens a window whose page answers `ask()` through IPC; `onMessage` can be replaced. */
function openWindow(app) {
  const win = app.createBrowserWindow({ title: 'Lifecycle regression', width: 300, height: 200 });
  const view = win.createWebview({ html: '<h1>lifecycle</h1>' });
  const page = { win, view, onMessage: () => {} };
  view.onIpcMessage(() => page.onMessage());
  return page;
}

/** Waits for a page message, asking again until the page has loaded. */
async function roundTrip(page) {
  let replied = false;
  page.onMessage = () => {
    replied = true;
  };
  await until(() => {
    if (!replied) page.view.evaluateScript('window.ipc.postMessage("pong")');
    return replied;
  }, 'page did not reply');
  page.onMessage = () => {};
}

async function expectNoPumps(stats, message) {
  const pumps = stats.pumps;
  await delay(200);
  check(stats.pumps === pumps, message);
}

if (process.argv[2] === 'process-exit') {
  // Exit from inside a pump callback while the integration still holds its handles.
  const { app } = await createApplication();
  const page = openWindow(app);
  await roundTrip(page);
  page.onMessage = () => {
    console.log(JSON.stringify({ exited: true }));
    process.exit(0);
  };
  page.view.evaluateScript('window.ipc.postMessage("exit")');
} else {
  let baselineFds;
  const fds = [];
  let waited = false;

  for (let index = 0; index < 3; index++) {
    const { app, stats } = await createApplication();
    const page = openWindow(app);
    await roundTrip(page);
    baselineFds ??= openFileDescriptors();

    // Restarted pumps must keep delivering page messages.
    for (let cycle = 0; cycle < 10; cycle++) {
      app.stop();
      app.run({ eventLoop });
      await roundTrip(page);
    }
    for (let cycle = 0; cycle < 100; cycle++) {
      app.stop();
      app.run({ eventLoop });
    }
    await roundTrip(page);

    // Stopping and restarting from a callback replaces the integration while it is pumping.
    let restarted = false;
    page.onMessage = () => {
      app.stop();
      app.run({ eventLoop });
      restarted = true;
    };
    page.view.evaluateScript('window.ipc.postMessage("restart")');
    await until(() => restarted, 'restart callback did not run');
    await roundTrip(page);

    app.stop();
    await expectNoPumps(stats, 'stopped application kept pumping');
    app.run({ eventLoop });
    await roundTrip(page);

    // Exiting from a callback must end the pump without another call to stop().
    page.onMessage = () => app.exit();
    page.view.evaluateScript('window.ipc.postMessage("exit")');
    await until(() => !stats.active, 'pump did not report the exit');
    check(page.win.isDisposed(), 'window was not disposed on exit');
    await expectNoPumps(stats, 'exited application kept pumping');
    check(page.view.isDisposed(), 'webview was not disposed on exit');

    waited ||= stats.waited;
    fds.push(openFileDescriptors());
  }

  console.log(JSON.stringify({ applications: fds.length, baselineFds, fds, waited }));
}
