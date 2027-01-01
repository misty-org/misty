// Only a pointer is saved. No provider credential ever passes through React.
import {
  isOnePasswordAccount,
  isOnePasswordReference,
  type OnePasswordCheck,
} from "@misty-ui/desktop";
import { ENGINE_NAMES } from "@misty/agent-kit/engines/engineNames";
import { invoke } from "@api/native/invoke";
import type { McpAddRequest } from "./api";
import type { McpEngineId, McpInventory } from "./types";

export type Destination = "env" | "header" | "bearer";
export type SecretServer = {
  engine: string;
  destination: Destination;
  name: string;
  target: string;
  key: string;
  reference: string;
};

export const engineLabel: Record<McpEngineId, string> = {
  claude: ENGINE_NAMES.claude,
  codex: ENGINE_NAMES.codex,
  grok: ENGINE_NAMES.grok,
  agy: ENGINE_NAMES.agy,
};

export function destinations(inventory: McpInventory | null, destination: Destination) {
  return (inventory?.engines ?? []).filter(
    (engine) =>
      Object.hasOwn(engineLabel, engine.id) &&
      engine.available &&
      engine.support === "native" &&
      engine.sources.length > 0 &&
      engine.config.errors.length === 0 &&
      (destination === "env" || engine.id !== "codex"),
  );
}

// Check under the selected CLI account only when the user asks. Unknown
// native versions, exceptions and any malformed response are never echoed.
export async function checkReference(
  reference: string,
  destination: Destination,
  account = "",
): Promise<OnePasswordCheck> {
  if (!isOnePasswordReference(reference) || (account && !isOnePasswordAccount(account)))
    return "invalid";
  try {
    const result = await invoke<unknown>("onepassword_check", {
      reference: account ? { reference, account } : reference,
      header: destination !== "env",
    });
    switch (result) {
      case "ready":
      case "timeout":
      case "unavailable":
      case "invalid":
      case "unreadable":
        return result;
      default:
        return "unavailable";
    }
  } catch {
    return "unavailable";
  }
}

const validName = /^[a-zA-Z0-9_][a-zA-Z0-9_-]{0,63}$/;
function endpoint(value: string) {
  if (!/^https:\/\/[a-z0-9.-]+(?::[0-9]+)?(?:\/[a-z0-9._~/-]*)?$/i.test(value)) return;
  try {
    const url = new URL(value);
    if (
      url.host &&
      url.protocol === "https:" &&
      !url.username &&
      !url.password &&
      !url.search &&
      !url.hash
    )
      return url.href;
  } catch {
    return;
  }
}

export function planSecretServer(
  fields: SecretServer,
  inventory: McpInventory | null,
): { error: string } | { request: McpAddRequest; detail: string } {
  const { destination, reference } = fields;
  const engine = destinations(inventory, destination).find((item) => item.id === fields.engine);
  if (!engine) return { error: "Choose an available CLI for this type of server." };
  const name = fields.name.trim();
  if (!validName.test(name) || name.toLowerCase() === "misty")
    return { error: "Choose a server name of up to 64 letters, numbers, underscores or dashes." };
  if (
    inventory?.engines.some((item) =>
      item.config.entries.some((entry) => entry.name.toLowerCase() === name.toLowerCase()),
    )
  )
    return { error: "That server name is already configured. Choose a different name." };
  if (!isOnePasswordReference(reference)) return { error: "Use a valid 1Password reference." };
  const target = fields.target.trim();
  const key = destination === "bearer" ? "Authorization" : fields.key.trim();
  if (destination === "env") {
    if (!/^[A-Za-z_][A-Za-z0-9_]{0,127}$/.test(key))
      return { error: "Enter an environment variable name, such as API_KEY." };
    if (!/^[a-zA-Z0-9_][a-zA-Z0-9._-]{0,127}$/.test(target))
      return { error: "Use a trusted local executable name without paths or arguments." };
    return {
      request: {
        name,
        engine: engine.id,
        ifAbsent: true,
        target: { transport: "stdio", command: target, args: [] },
        env: [[key, reference]],
        headers: [],
      },
      detail:
        engineLabel[engine.id] +
        " will save the reference as " +
        key +
        " for the local command " +
        target +
        ".",
    };
  }
  const url = endpoint(target);
  if (!url)
    return { error: "Use an HTTPS address without credentials, a query string or a fragment." };
  if (!/^[A-Za-z0-9_][A-Za-z0-9_-]{0,127}$/.test(key))
    return { error: "Enter an HTTP header name." };
  const value = destination === "bearer" ? "Bearer " + reference : reference;
  return {
    request: {
      name,
      engine: engine.id,
      ifAbsent: true,
      target: { transport: "http", url },
      env: [],
      headers: [[key, value]],
    },
    detail:
      engineLabel[engine.id] +
      " will save the reference for the " +
      key +
      " header sent to " +
      url +
      ".",
  };
}
