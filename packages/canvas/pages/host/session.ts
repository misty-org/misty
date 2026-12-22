// What the engine reads about the open document and the person, set by the host app. There is
// no network here: the host owns the Y.Doc, its sync and the awareness.
import type * as Y from "yjs";
import type { Awareness } from "y-protocols/awareness";
import type { CanvasUser, Role } from "../../shared";
import { bridge } from "../lib/bridge";
import { createStore } from "../lib/store";

export interface Session {
  role: Role;
  doc: Y.Doc;
  awareness: Awareness;
  user: CanvasUser;
  /** The open document, for links to its blocks. */
  file?: { id: string; name?: string } | null;
  perms?: { download?: boolean; comment?: boolean; mention?: boolean };
  /** A local document with no host behind it (links are the page's own). */
  demo?: boolean;
}

export const sessionStore = createStore<Session | null>(null);

/** Sets the open session; the bridge's `session`, `doc` and `awareness` follow it. */
export function setSession(s: Session | null) {
  sessionStore.set(s);
  if (s) Object.assign(bridge, { session: s, doc: s.doc, awareness: s.awareness });
}

export const getSession = () => sessionStore.get();
