import { createRequire } from 'node:module';
import { expect, jest, test } from 'bun:test';

const require = createRequire(import.meta.url);
const { ApplicationEventLoop } = require('../../dist/internal/application/event-loop.js');

test('event loop starts once with a 16ms default and stops cleanly', () => {
  jest.useFakeTimers();
  try {
    const pumpCalls = [];
    const loop = new ApplicationEventLoop(() => {
      pumpCalls.push('pump');
      return true;
    });

    loop.start();
    loop.start({ interval: 3 });
    expect(jest.getTimerCount()).toBe(1);
    jest.advanceTimersByTime(15);
    expect(pumpCalls).toEqual([]);
    jest.advanceTimersByTime(1);
    expect(pumpCalls).toEqual(['pump']);
    loop.stop();
    loop.stop();
    expect(jest.getTimerCount()).toBe(0);
  } finally {
    jest.useRealTimers();
  }
});

test('event loop stops itself when native pumping returns false', () => {
  jest.useFakeTimers();
  try {
    let pumps = 0;
    const loop = new ApplicationEventLoop(() => {
      pumps += 1;
      return false;
    });

    loop.start({ interval: 10, ref: false });
    jest.advanceTimersByTime(10);
    jest.advanceTimersByTime(100);
    expect(pumps).toBe(1);
    expect(jest.getTimerCount()).toBe(0);
  } finally {
    jest.useRealTimers();
  }
});

/** Records calls from the event loop and lets a test run its prepare callback on demand. */
function fakeNativeLoop() {
  const calls = [];
  let onPrepare = null;
  const factory = (callback, keepAlive) => {
    calls.push(['create', keepAlive]);
    onPrepare = callback;
    return {
      setKeepAlive: (value) => calls.push(['setKeepAlive', value]),
      close: () => calls.push(['close']),
    };
  };
  return {
    calls,
    factory,
    prepare(timeoutMs) {
      if (onPrepare === null) throw new Error('native loop was never created');
      onPrepare(timeoutMs);
    },
  };
}

test('event loop prefers the native integration and starts no timer', () => {
  jest.useFakeTimers();
  try {
    const native = fakeNativeLoop();
    const loop = new ApplicationEventLoop(() => true, native.factory);

    loop.start({ interval: 3 });
    loop.start();

    expect(native.calls).toEqual([['create', true]]);
    expect(jest.getTimerCount()).toBe(0);
  } finally {
    jest.useRealTimers();
  }
});

test('event loop passes ref: false to the native integration as keepAlive', () => {
  const native = fakeNativeLoop();
  const loop = new ApplicationEventLoop(() => true, native.factory);

  loop.start({ ref: false });

  expect(native.calls).toEqual([['create', false]]);
});

test('native prepare callbacks pump with the libuv timeout', () => {
  const timeouts = [];
  const native = fakeNativeLoop();
  const loop = new ApplicationEventLoop((timeoutMs) => {
    timeouts.push(timeoutMs);
    return true;
  }, native.factory);

  loop.start();
  native.prepare(12);
  native.prepare(Infinity);

  expect(timeouts).toEqual([12, Infinity]);
});

test('event loop reports pumping only while a native pump runs', () => {
  const observed = [];
  const native = fakeNativeLoop();
  let loop;
  loop = new ApplicationEventLoop(() => {
    observed.push(loop.isPumping);
    return true;
  }, native.factory);

  loop.start();
  native.prepare(0);

  expect(observed).toEqual([true]);
  expect(loop.isPumping).toBe(false);
});

test('event loop closes the native integration once when pumping returns false', () => {
  const native = fakeNativeLoop();
  const loop = new ApplicationEventLoop(() => false, native.factory);

  loop.start();
  native.prepare(0);
  loop.stop();

  expect(native.calls).toEqual([['create', true], ['close']]);
});

test('event loop can restart the native integration after stopping', () => {
  const native = fakeNativeLoop();
  const loop = new ApplicationEventLoop(() => true, native.factory);

  loop.start();
  loop.stop();
  loop.start({ ref: false });

  expect(native.calls).toEqual([['create', true], ['close'], ['create', false]]);
});

test('event loop resets pumping state when a native pump throws', () => {
  const native = fakeNativeLoop();
  const loop = new ApplicationEventLoop(() => {
    throw new Error('pump failed');
  }, native.factory);

  loop.start();

  expect(() => native.prepare(0)).toThrow('pump failed');
  expect(loop.isPumping).toBe(false);
});

test('event loop falls back to a timer without a waiting timeout when no integration exists', () => {
  jest.useFakeTimers();
  try {
    const timeouts = [];
    const factoryCalls = [];
    const loop = new ApplicationEventLoop(
      (timeoutMs) => {
        timeouts.push(timeoutMs);
        return true;
      },
      (_onPrepare, keepAlive) => {
        factoryCalls.push(keepAlive);
        return null;
      },
    );

    loop.start({ interval: 5 });
    jest.advanceTimersByTime(10);
    loop.stop();

    expect(factoryCalls).toEqual([true]);
    expect(timeouts).toEqual([undefined, undefined]);
    expect(jest.getTimerCount()).toBe(0);
  } finally {
    jest.useRealTimers();
  }
});

test('eventLoop "timer" polls on a timer without opening the native integration', () => {
  jest.useFakeTimers();
  try {
    let pumps = 0;
    const native = fakeNativeLoop();
    const loop = new ApplicationEventLoop(() => {
      pumps += 1;
      return true;
    }, native.factory);

    loop.start({ eventLoop: 'timer', interval: 5 });
    jest.advanceTimersByTime(5);
    loop.stop();

    expect(native.calls).toEqual([]);
    expect(pumps).toBe(1);
    expect(jest.getTimerCount()).toBe(0);
  } finally {
    jest.useRealTimers();
  }
});

test('eventLoop "native" opens the native integration when available', () => {
  const native = fakeNativeLoop();
  const loop = new ApplicationEventLoop(() => true, native.factory);

  loop.start({ eventLoop: 'native' });

  expect(native.calls).toEqual([['create', true]]);
});

test('eventLoop "native" throws and starts no timer when the integration is unavailable', () => {
  jest.useFakeTimers();
  try {
    const withoutFactory = new ApplicationEventLoop(() => true);
    const factoryReturnsNull = new ApplicationEventLoop(
      () => true,
      () => null,
    );

    expect(() => withoutFactory.start({ eventLoop: 'native' })).toThrow(
      'Native event loop integration is not available',
    );
    expect(() => factoryReturnsNull.start({ eventLoop: 'native' })).toThrow(
      'Native event loop integration is not available',
    );
    expect(jest.getTimerCount()).toBe(0);
  } finally {
    jest.useRealTimers();
  }
});

test('auto propagates native initialization errors instead of falling back', () => {
  jest.useFakeTimers();
  try {
    const loop = new ApplicationEventLoop(
      () => true,
      () => {
        throw new Error('libuv initialization failed');
      },
    );
    expect(() => loop.start()).toThrow('libuv initialization failed');
    expect(jest.getTimerCount()).toBe(0);
  } finally {
    jest.useRealTimers();
  }
});

test('unknown eventLoop values throw a TypeError, even while running', () => {
  const native = fakeNativeLoop();
  const loop = new ApplicationEventLoop(() => true, native.factory);

  expect(() => loop.start({ eventLoop: 'fast' })).toThrow(TypeError);
  expect(native.calls).toEqual([]);

  loop.start();
  expect(() => loop.start({ eventLoop: 42 })).toThrow(TypeError);
  expect(native.calls).toEqual([['create', true]]);
});
