import { _NodeEventLoop as NodeEventLoop } from '../../../js-bindings';
import type { NativeEventLoop } from './event-loop';

/**
 * Attaches the native event pump to the host's libuv loop, or returns `null` when the runtime
 * or platform has no supported integration and the caller should poll instead.
 * @param onPrepare Called by libuv with the longest time the pump may wait (zero when polling).
 * @param keepAlive Whether the integration keeps the process alive.
 */
export function createNativeEventLoop(
  onPrepare: (timeoutMs: number) => void,
  keepAlive: boolean,
): NativeEventLoop | null {
  // Trust the host's exported libuv functions. Do not use runtime names or catch errors from
  // hosts whose exports do not work. Older bindings may not include the integration at all.
  if (typeof NodeEventLoop !== 'function' || !NodeEventLoop.isSupported()) {
    return null;
  }
  return new NodeEventLoop(onPrepare, keepAlive);
}
