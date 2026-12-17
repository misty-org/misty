// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
interface InputQueueOptions {
  write: (data: string) => Promise<void>;
  reopen: () => Promise<void>;
  isSessionGone: (error: unknown) => boolean;
  onWriteError?: (error: unknown) => void;
}

interface TerminalInputQueue {
  clear: () => void;
  send: (data: string) => Promise<void>;
}

export function createInputQueue({
  write,
  reopen,
  isSessionGone,
  onWriteError,
}: InputQueueOptions): TerminalInputQueue {
  let pending = "";
  let draining: Promise<void> | null = null;

  const drain = async () => {
    try {
      while (pending) {
        const chunk = pending;
        pending = "";
        try {
          await write(chunk);
        } catch (error) {
          if (!isSessionGone(error)) {
            if (onWriteError) {
              pending = "";
              onWriteError(error);
            }
            continue;
          }
          try {
            await reopen();
            await write(chunk);
          } catch {}
        }
      }
    } finally {
      draining = null;
    }
  };

  return {
    // A control change cannot retract a dispatched write. Discard everything
    // still buffered, even when this viewer regains control before it settles.
    clear() {
      pending = "";
    },
    send(data) {
      if (!data) return Promise.resolve();
      pending += data;
      draining ??= drain();
      return draining;
    },
  };
}
