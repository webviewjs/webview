import { _NodeEventLoop as NodeEventLoop } from '../../../js-bindings';
import type { NativeEventLoop } from './event-loop';
import { hostsLibuvLoop } from './host-runtime';

/**
 * Attaches the native event pump to the host's libuv loop, or returns `null` when the runtime
 * or platform has no supported integration and the caller should poll instead.
 * @param onPrepare Called before each libuv poll with the longest time the pump may wait.
 * @param keepAlive Whether the integration keeps the process alive.
 */
export function createNativeEventLoop(
  onPrepare: (timeoutMs: number) => void,
  keepAlive: boolean,
): NativeEventLoop | null {
  // Older or replaced bindings may not include the integration at all.
  if (typeof NodeEventLoop !== 'function' || !hostsLibuvLoop(process.versions) || !NodeEventLoop.isSupported()) {
    return null;
  }
  return new NodeEventLoop(onPrepare, keepAlive);
}
