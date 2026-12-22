import type { Terminal } from "@xterm/xterm";
import { terminalAPI } from "./terminal_api";
import { subscribeTerminalOutput } from "./sessions";
import { terminalGraphics } from "./terminal_graphics";
import { terminalClientId } from "./terminal_surface";

type Viewer = {
  screen?: Pick<Terminal, "cols" | "rows" | "resize" | "write" | "reset"> &
    Partial<Pick<Terminal, "element" | "buffer">>;
  visible: () => boolean;
  // Only mirrors receive an action. The active viewer owns keyboard input,
  // PTY size, terminal query replies and local clipboard offers together.
  control: (take: (() => void) | null | "suspended") => void;
};

type Connection = {
  views: number;
  pending: Promise<void>;
  attached: Set<Viewer>;
  owner?: Viewer;
  suspended: boolean;
};
const connections = new Map<string, Connection>();

// Herdr sends absolute cursor positions. Wrapping the same screen at a
// mirror's narrower width corrupts the layout, so let that pane scroll.
function mirrorSize(connection: Connection, target: Viewer) {
  const source = connection.owner?.screen;
  const screen = target.screen;
  if (!source || !screen || source === screen) return;
  if (source.cols !== screen.cols || source.rows !== screen.rows) {
    screen.resize(source.cols, source.rows);
  }
}

// Hub and the Toolkit can both display one approved native client.
// Never let a newly mounted mirror steal control from a visible owner.
function refresh(connection: Connection, preferred?: Viewer) {
  const previous = connection.owner;
  const visible =
    preferred ??
    (previous?.visible() ? previous : [...connection.attached].find((view) => view.visible()));
  // Modal menus temporarily hide every viewer from the accessibility tree.
  // Pause the owner in place, including when the first attach finishes under a menu.
  const next = visible ?? previous ?? connection.attached.values().next().value;
  const suspended = !visible;
  if (previous === next && suspended === connection.suspended) return;
  connection.owner = next;
  connection.suspended = suspended;
  if (previous && previous !== next) offerControl(connection, previous);
  next?.control(suspended ? "suspended" : null);
}

function offerControl(connection: Connection, viewer: Viewer) {
  viewer.control(() => {
    if (connection.attached.has(viewer) && viewer.visible()) refresh(connection, viewer);
  });
}

// The host can emit its reset frame before the attach resolves. Keep that
// frame out of xterm (including OSC handlers) until this exact viewer has
// passed the native scope check. Never reuse a previous viewer's backlog.
function watchScreen(id: string, screen: NonNullable<Viewer["screen"]>) {
  let approved = false;
  let pending: string | undefined;
  let overflow = false;
  let graphics: ReturnType<typeof terminalGraphics>;
  const write = (data: string, reset: boolean) => {
    if (reset) {
      graphics?.clear();
      screen.reset();
    }
    const text = graphics ? graphics.filter(data) : data;
    if (text) screen.write(text);
  };
  const unsubscribe = subscribeTerminalOutput(id, (data, reset) => {
    if (approved) {
      write(data, reset);
      return;
    }
    if (reset) {
      pending = "";
      overflow = false;
    }
    if (pending === undefined || overflow) return;
    // Allow one maximum wire frame and in-flight live updates.
    if (pending.length + data.length > 4 * 1024 * 1024) {
      pending = undefined;
      overflow = true;
    } else {
      pending += data;
    }
  });
  return {
    dispose() {
      unsubscribe();
      graphics?.dispose();
      graphics = undefined;
      pending = undefined;
    },
    approve() {
      if (overflow) throw new Error("Terminal output changed too quickly. Reconnect to reload it.");
      if (terminalClientId.test(id)) graphics = terminalGraphics(screen);
      approved = true;
      if (pending === undefined) return;
      write(pending, true);
      pending = undefined;
    },
  };
}

// An xterm view can unmount while a native attach is in flight. Serialize
// attach and release per client, and keep the host subscribed for mirrors.
export function attachTerminalViewer(
  scope: string,
  id: string,
  attach: () => Promise<void>,
  viewer?: Viewer,
) {
  const key = JSON.stringify([scope, id]);
  const connection: Connection = connections.get(key) ?? {
    views: 0,
    pending: Promise.resolve(),
    attached: new Set(),
    suspended: false,
  };
  connections.set(key, connection);
  connection.views++;
  let released = false;
  let output: ReturnType<typeof watchScreen> | undefined;
  const ready = connection.pending.then(async () => {
    if (released) return;
    if (viewer) mirrorSize(connection, viewer);
    if (viewer?.screen) output = watchScreen(id, viewer.screen);
    await attach();
    if (!viewer || released) return;
    connection.attached.add(viewer);
    refresh(connection);
    if (connection.owner !== viewer) {
      offerControl(connection, viewer);
      mirrorSize(connection, viewer);
    }
    output?.approve();
  });
  // Return the actual result to the caller. A failed attach never poisons a retry.
  connection.pending = ready.catch(() => undefined);
  return {
    ready,
    syncSize() {
      if (released || connection.suspended || connection.owner !== viewer) return;
      for (const other of connection.attached) mirrorSize(connection, other);
    },
    refresh: () => {
      if (!released) refresh(connection);
    },
    release() {
      if (released) return Promise.resolve();
      released = true;
      output?.dispose();
      output = undefined;
      if (viewer && connection.attached.delete(viewer) && connection.owner === viewer) {
        connection.owner = undefined;
        refresh(connection);
      }
      if (--connection.views) return Promise.resolve();
      const detach = connection.pending.then(async () => {
        if (connection.views) return;
        try {
          await terminalAPI.detach(scope, id);
        } finally {
          if (!connection.views && connections.get(key) === connection) connections.delete(key);
        }
      });
      connection.pending = detach.catch(() => undefined);
      return detach;
    },
  };
}
