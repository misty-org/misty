// Counts what React draws and times keys and clicks. It has to be in place before React loads.

interface Fiber {
  tag: number;
  flags: number;
  type: { name?: string; render?: { name?: string }; type?: { name?: string } } | null;
  child: Fiber | null;
  sibling: Fiber | null;
  alternate: Fiber | null;
}

const performedWork = 1;
/** React's numbers for components written as functions, plain, with a ref and remembered with nothing around them. */
const functionTags = new Set([0, 11, 15]);

let counting = false;
let renders: Record<string, number> = {};
let commits = 0;
let drawnAt = 0;

/** Without the number a build adds to a name that is there twice. */
const nameOf = ({ type }: Fiber) =>
  (type?.name || type?.render?.name || type?.type?.name || "(no name)").replace(/\d+$/, "");

function countChanged(start: Fiber) {
  const waiting = [start];
  for (let fiber = waiting.pop(); fiber; fiber = waiting.pop()) {
    if (functionTags.has(fiber.tag) && (!fiber.alternate || fiber.flags & performedWork))
      renders[nameOf(fiber)] = (renders[nameOf(fiber)] ?? 0) + 1;
    if (fiber.child && fiber.child !== fiber.alternate?.child)
      for (let child: Fiber | null = fiber.child; child; child = child.sibling) waiting.push(child);
  }
}

Object.assign(window, {
  __REACT_DEVTOOLS_GLOBAL_HOOK__: {
    supportsFiber: true,
    inject: () => 1,
    onCommitFiberUnmount() {},
    onPostCommitFiberRoot() {},
    onCommitFiberRoot(_renderer: number, root: { current: Fiber }) {
      drawnAt = performance.now();
      if (!counting) return;
      commits++;
      countChanged(root.current);
    },
  },
});

export function startCounting() {
  renders = {};
  commits = 0;
  counting = true;
}

/** What was drawn since `startCounting`, by component. */
export function stopCounting() {
  counting = false;
  return { commits, renders };
}

/** How long ago anything was drawn. */
export const sinceDrawn = () => performance.now() - drawnAt;

/** Runs once the browser has painted the frame that `requestAnimationFrame` prepares next. */
function afterNextPaint(run: (frameStart: number, painted: number) => void) {
  requestAnimationFrame(() => {
    const frameStart = performance.now();
    const channel = new MessageChannel();
    channel.port1.onmessage = () => run(frameStart, performance.now());
    channel.port2.postMessage(null);
  });
}

export interface KeyTime {
  /** From the key going down until its letter was painted, with the wait for the screen's next frame. */
  shown: number;
  /** The same without that wait: how long the page was busy with the key. */
  work: number;
}

/** Times every letter typed until `stop`. */
export function timeKeys() {
  const times: KeyTime[] = [];
  let pressed = 0;
  const onKey = (event: KeyboardEvent) => {
    pressed = event.timeStamp;
  };
  const onInput = () => {
    const start = pressed;
    // Here every other listener has had the letter, and React draws before the microtask runs.
    let handled = 0;
    queueMicrotask(() => {
      handled = performance.now();
    });
    afterNextPaint((frameStart, painted) =>
      times.push({ shown: painted - start, work: handled - start + painted - frameStart }),
    );
  };
  window.addEventListener("keydown", onKey, true);
  window.addEventListener("input", onInput);
  return {
    stop() {
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("input", onInput);
      return times;
    },
  };
}

/** From the next press of the mouse until something that matches `selector` is painted. */
export const timeClick = (selector: string) =>
  new Promise<number>((done) => {
    window.addEventListener(
      "pointerdown",
      (event) => {
        const look = () =>
          afterNextPaint((_, painted) => {
            const found = [...document.querySelectorAll(selector)].some((item) =>
              item.checkVisibility({ visibilityProperty: true, opacityProperty: true }),
            );
            if (found) done(painted - event.timeStamp);
            else look();
          });
        look();
      },
      { capture: true, once: true },
    );
  });
