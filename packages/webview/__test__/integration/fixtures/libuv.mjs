// Run in a real Node process. No display server or Application instance is needed.
import { createRequire } from 'node:module';
import { setTimeout as delay } from 'node:timers/promises';

const require = createRequire(import.meta.url);
const { _NodeEventLoop: NodeEventLoop } = require(process.argv[3] ?? '../../../js-bindings.js');
const scenario = process.argv[2];

function check(value, message) {
  if (!value) throw new Error(message);
}

check(NodeEventLoop.isSupported(), 'Node does not expose the required libuv symbols');

if (scenario === 'unref' || scenario === 'set-unref') {
  const loop = new NodeEventLoop(() => {}, scenario === 'set-unref');
  if (scenario === 'set-unref') loop.setKeepAlive(false);
  process.once('beforeExit', () => {
    loop.close();
    console.log('unreferenced');
  });
} else if (scenario === 'process-exit') {
  const loop = new NodeEventLoop(() => {
    check(loop, 'integration was not retained');
    console.log('exited');
    process.exit(0);
  }, true);
} else {
  for (let index = 0; index < 3; index++) {
    let calls = 0;
    let tick = false;
    await new Promise((resolve) => {
      const loop = new NodeEventLoop((timeout) => {
        check(typeof timeout === 'number' && timeout >= 0, 'invalid pump timeout');
        if (process.platform !== 'darwin') check(timeout === 0, 'unexpected waiting pump');
        if (++calls === 3) {
          // Stop from inside the native callback, including repeated close.
          loop.close();
          loop.close();
          process.nextTick(() => {
            tick = true;
          });
          Promise.resolve().then(resolve);
        }
      }, true);
    });
    await delay(40);
    check(tick, 'nextTick did not run after the native callback');
    check(calls === 3, 'closed integration continued pumping');
  }
  console.log('pumped');
}
