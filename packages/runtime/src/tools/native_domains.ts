import type { ToolResult } from "../standard.js";
import { textResult, type ActionSafety, type DomainAction, type DomainSpec } from "./router.js";
import type { MistyToolContext } from "./domains.js";

export const NATIVE_DOMAIN_NAMES = [
  "preview",
  "theme",
] as const;

export type NativeDomainName = (typeof NATIVE_DOMAIN_NAMES)[number];

export type NativeDomainHandler = (
  action: string,
  input: Record<string, unknown>,
  ctx: MistyToolContext,
) => Promise<ToolResult> | ToolResult;

type PropMap = Record<string, unknown>;

function nativeAction(
  domain: NativeDomainName,
  name: string,
  summary: string,
  safety: ActionSafety,
  properties: PropMap = {},
  required: string[] = [],
  signature?: string,
): DomainAction<MistyToolContext> {
  return {
    name,
    summary,
    ...(signature ? { signature } : {}),
    ...(safety === "read" ? { readOnly: true } : {}),
    safety,
    inputSchema: { type: "object", properties, required, additionalProperties: true },
    async execute(input, ctx) {
      const handler = ctx.native?.[domain];
      if (!handler) {
        return textResult(`The ${domain} host handler is not connected in this session.`, true);
      }
      return handler(name, input, ctx);
    },
  };
}

export function createNativeDomains(): DomainSpec<MistyToolContext>[] {
  const preview: DomainSpec<MistyToolContext> = {
    name: "preview",
    description: "See the open Work workspace and show a running dev server in its live preview.",
    actions: [
      nativeAction("preview", "list", "Show the Work workspace that can host a live preview.", "read"),
      nativeAction("preview", "open", "Open a dev server's URL in the workspace's live preview.", "write", { url: { type: "string" }, terminalId: { type: "string", description: "The workspace terminal running the dev server." } }, ["url", "terminalId"]),
    ],
  };

  const theme: DomainSpec<MistyToolContext> = {
    name: "theme",
    description: "Inspect and switch the Misty desktop appearance theme.",
    actions: [
      nativeAction("theme", "get", "Read the active Misty appearance theme.", "read"),
      nativeAction("theme", "list", "List available appearance themes.", "read"),
      nativeAction("theme", "set", "Switch the Misty appearance theme.", "write", { theme: { type: "string" } }, ["theme"]),
    ],
  };

  return [preview, theme];
}
