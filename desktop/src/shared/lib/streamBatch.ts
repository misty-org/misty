/** How long words an agent streams are gathered. The transcript lets them appear smoothly between two batches. */
const gatherMs = 80;

const batches = new Set<() => void>();
let timer: ReturnType<typeof setTimeout> | undefined;
let lastShown = 0;

/** Every batch is handed on in the same task, so the page draws once for all of them. */
function handOnSoon() {
  // The first words after a pause don't wait.
  timer ??= setTimeout(
    () => {
      timer = undefined;
      lastShown = performance.now();
      for (const flush of batches) flush();
    },
    Math.max(0, lastShown + gatherMs - performance.now()),
  );
}

/**
 * Gathers the pieces that runs stream and hands them on together. `join` adds a piece to the one before it, or
 * answers false when it has to stay apart. Flush a run before anything of it that is not a piece, which keeps the order.
 */
export function batchStream<Piece>(
  join: (last: Piece, next: Piece) => boolean,
  handOn: (pieces: ReadonlyMap<string, readonly Piece[]>) => void,
) {
  const waiting = new Map<string, Piece[]>();
  const flushAll = () => {
    if (!waiting.size) return;
    const pieces = new Map(waiting);
    waiting.clear();
    handOn(pieces);
  };
  batches.add(flushAll);
  return {
    add(runId: string, piece: Piece) {
      const pieces = waiting.get(runId);
      const last = pieces?.at(-1);
      if (!pieces) waiting.set(runId, [piece]);
      else if (!last || !join(last, piece)) pieces.push(piece);
      handOnSoon();
    },
    flush(runId: string) {
      const pieces = waiting.get(runId);
      if (!pieces) return;
      waiting.delete(runId);
      handOn(new Map([[runId, pieces]]));
    },
  };
}
