import { PLUGIN_DECLARATIVE_MESSAGES } from "@plugin-protocol/plugins/declarative/plugin-declarative-message-names";
import { validatePluginUiTree, type PluginUiNode } from "@misty/ui";

export interface ComponentsHostState {
  tree: PluginUiNode | null;
  revision: number;
  error?: string;
}

export interface ComponentsHostController {
  handleGuestMessage(message: unknown): {
    ack?: {
      evt: typeof PLUGIN_DECLARATIVE_MESSAGES.ack;
      document: string;
      revision: number;
      accepted: boolean;
    };
    hydrateNeeded?: boolean;
    state: ComponentsHostState;
  };
  createEventMessage(
    callback: string,
    args: unknown[],
  ): {
    evt: typeof PLUGIN_DECLARATIVE_MESSAGES.event;
    document: string;
    revision: number;
    callback: string;
    args: unknown[];
  };
  createHydrateMessage(context: Record<string, unknown>): {
    evt: typeof PLUGIN_DECLARATIVE_MESSAGES.hydrate;
    document: string;
    context: Record<string, unknown>;
  };
  createVisibilityMessage(visible: boolean): {
    evt: typeof PLUGIN_DECLARATIVE_MESSAGES.visibility;
    document: string;
    visible: boolean;
  };
  getState(): ComponentsHostState;
}

function normalizeGuestMessage(
  raw: unknown,
): { evt: string; body: Record<string, unknown> } | null {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return null;
  const obj = raw as Record<string, unknown>;
  if (obj.kind === "evt" && typeof obj.event === "string") {
    const payload =
      obj.payload && typeof obj.payload === "object" && !Array.isArray(obj.payload)
        ? (obj.payload as Record<string, unknown>)
        : {};
    return { evt: obj.event, body: payload };
  }
  if (typeof obj.evt === "string") {
    return { evt: obj.evt, body: obj };
  }
  return null;
}

export function createComponentsHost(documentId: string): ComponentsHostController {
  let state: ComponentsHostState = { tree: null, revision: 0 };

  return {
    getState: () => state,
    createHydrateMessage(context) {
      return {
        evt: PLUGIN_DECLARATIVE_MESSAGES.hydrate,
        document: documentId,
        context,
      };
    },
    createVisibilityMessage(visible) {
      return {
        evt: PLUGIN_DECLARATIVE_MESSAGES.visibility,
        document: documentId,
        visible,
      };
    },
    createEventMessage(callback, args) {
      return {
        evt: PLUGIN_DECLARATIVE_MESSAGES.event,
        document: documentId,
        revision: state.revision,
        callback,
        args,
      };
    },
    handleGuestMessage(raw) {
      const normalized = normalizeGuestMessage(raw);
      if (!normalized) return { state };
      const { evt, body } = normalized;
      if (body.document !== documentId) return { state };

      if (evt === PLUGIN_DECLARATIVE_MESSAGES.ready) {
        return { state, hydrateNeeded: true };
      }

      if (evt === PLUGIN_DECLARATIVE_MESSAGES.error) {
        const message =
          typeof body.message === "string" ? body.message : "Plugin panel threw an error.";
        state = { ...state, error: message };
        return { state };
      }

      if (evt === PLUGIN_DECLARATIVE_MESSAGES.render) {
        const revision = typeof body.revision === "number" ? body.revision : state.revision + 1;
        const checked = validatePluginUiTree(body.tree);
        if (!checked.ok) {
          state = { ...state, error: checked.error };
          return {
            state,
            ack: {
              evt: PLUGIN_DECLARATIVE_MESSAGES.ack,
              document: documentId,
              revision,
              accepted: false,
            },
          };
        }
        state = { tree: checked.tree, revision, error: undefined };
        return {
          state,
          ack: {
            evt: PLUGIN_DECLARATIVE_MESSAGES.ack,
            document: documentId,
            revision,
            accepted: true,
          },
        };
      }

      return { state };
    },
  };
}
