import type { ApplicationRunOptions } from '../../../js-bindings';

/** An open native event loop integration that calls back before each libuv poll. */
export interface NativeEventLoop {
  /** Whether the integration keeps the JavaScript runtime alive. */
  setKeepAlive(keepAlive: boolean): void;
  /** Stops the callbacks and releases the native handles. */
  close(): void;
}

/**
 * Opens a native integration that calls `onPrepare` with the longest time in milliseconds the
 * pump may wait, or returns `null` when the runtime or platform has none.
 */
export type NativeEventLoopFactory = (
  onPrepare: (timeoutMs: number) => void,
  keepAlive: boolean,
) => NativeEventLoop | null;

export class ApplicationEventLoop {
  /** Active interval timer, absent unless the loop runs on the polling fallback. */
  #timer?: NodeJS.Timeout;
  /** Active native integration, absent unless the loop runs on the host's event loop. */
  #native?: NativeEventLoop;
  /** Pumps native events, waiting up to `timeoutMs` if given, and reports whether to keep running. */
  readonly #pumpEvents: (timeoutMs?: number) => boolean;
  /** Opens the native integration, if the runtime provides one. */
  readonly #createNativeLoop: NativeEventLoopFactory | undefined;
  /** Whether a native pump call is currently on the stack. */
  #pumping = false;

  /**
   * Creates an event loop around the native application event pump.
   * @param pumpEvents Polls the native event queue and returns whether to keep running.
   * @param createNativeLoop Opens a native event loop integration. Without one, or when it
   * returns `null`, the loop polls on a timer.
   */
  constructor(pumpEvents: (timeoutMs?: number) => boolean, createNativeLoop?: NativeEventLoopFactory) {
    this.#pumpEvents = pumpEvents;
    this.#createNativeLoop = createNativeLoop;
  }

  /** Whether native events are being pumped right now, including callbacks dispatched by the pump. */
  get isPumping(): boolean {
    return this.#pumping;
  }

  /**
   * Starts pumping unless the loop is already running. Uses the native integration when
   * available; otherwise polls on a timer.
   * @param options Poll interval for the timer fallback and whether the loop keeps the
   * runtime alive.
   */
  start(options: ApplicationRunOptions = {}): void {
    if (this.#timer !== undefined || this.#native !== undefined) {
      return;
    }

    const shouldRef = options.ref ?? true;
    const native = this.#createNativeLoop?.((timeoutMs) => this.#pump(timeoutMs), shouldRef) ?? null;
    if (native !== null) {
      this.#native = native;
      return;
    }

    const interval = options.interval ?? 16;
    const timer = setInterval(() => this.#pump(), interval);
    if (!shouldRef) {
      timer.unref();
    }
    this.#timer = timer;
  }

  /** Stops pumping and releases the timer or native integration. */
  stop(): void {
    if (this.#native !== undefined) {
      const native = this.#native;
      this.#native = undefined;
      native.close();
    }
    if (this.#timer !== undefined) {
      clearInterval(this.#timer);
      this.#timer = undefined;
    }
  }

  #pump(timeoutMs?: number): void {
    this.#pumping = true;
    try {
      if (!this.#pumpEvents(timeoutMs)) {
        this.stop();
      }
    } finally {
      this.#pumping = false;
    }
  }
}
