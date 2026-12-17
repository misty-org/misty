import { PLUGIN_DECLARATIVE_MESSAGES } from "@plugin-protocol/plugins/declarative/plugin-declarative-message-names";
import { validatePluginUiTree, type PluginUiNode } from "@misty/ui";

export interface ComponentsHostState {
  tree: PluginUiNode | null;
  revision: number;
  error?: string;
}

export interface ComponentsHostController {
  handleGuestMessage(message: unknown): {
    ack?: { evt: typeof PLUGIN_DECLARATIVE_MESSAGES.ack; document: string; revision: number; accepted: boolean };
    state: ComponentsHostState;
  };
  createEventMessage(callback: string, args: unknown[]): {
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
  getState(): ComponentsHostState;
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
      if (!raw || typeof raw !== "object" || Array.isArray(raw)) return { state };
      const msg = raw as Record<string, unknown>;
      if (msg.document !== documentId) return { state };

      if (msg.evt === PLUGIN_DECLARATIVE_MESSAGES.error) {
        const message = typeof msg.message === "string" ? msg.message : "Plugin panel threw an error.";
        state = { ...state, error: message };
        return { state };
      }

      if (msg.evt === PLUGIN_DECLARATIVE_MESSAGES.render) {
        const revision = typeof msg.revision === "number" ? msg.revision : state.revision + 1;
        const checked = validatePluginUiTree(msg.tree);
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
