import type { ExtensionItem, SecurityVerdict } from "./extension_items";

/** An extension as another device sees it. Its ID stands for it, and no path on the computer is told. */
export interface ListedExtension extends ExtensionItem {
  /** It can be uninstalled or disconnected here, unlike what the agents' own CLIs were given. */
  removable: boolean;
  /** The switch in the agent's own config, for a server that is set up there. */
  config?: { on: boolean; readonly?: string };
  /** A sign-in that another device started: open in that computer's browser, or how it failed. */
  signIn?: { waiting: boolean; problem?: string };
}

export interface ListedExtensionRepo {
  url: string;
  name: string;
  commit: string;
  extensions: number;
}

export interface ScannedExtensionRepo extends ListedExtensionRepo {
  formats: string[];
  verdict: SecurityVerdict;
  findings: { message: string; path?: string; critical: boolean }[];
}

export type ExtensionChange =
  | { engine: string; on: boolean }
  | { bot: string; on: boolean }
  /**
   * Turning it off here uninstalls it, or signs a connected app out. Turning on one that needs a
   * sign-in opens its page in the computer's own browser, and the sign-in ends and stays there.
   */
  | { installed: boolean }
  | { updated: true }
  | { config: boolean };

type Done = Record<string, never>;

/** What another device can ask about a computer's skills and MCP servers. */
export interface ExtensionRequests {
  "extensions.list": {
    /** `updates` looks at every added repository again first. */
    args: { updates?: boolean };
    answer: {
      items: ListedExtension[];
      bots: { id: string; name: string }[];
      repos: ListedExtensionRepo[];
    };
  };
  "extensions.change": { args: { id: string; change: ExtensionChange }; answer: Done };
  /** Reads a repository and checks it. Nothing is added yet. */
  "extensions.repo.scan": { args: { url: string }; answer: ScannedExtensionRepo };
  /** Adds the version that was read. */
  "extensions.repo.save": { args: { url: string; commit: string }; answer: Done };
  "extensions.repo.remove": { args: { url: string }; answer: Done };
}
