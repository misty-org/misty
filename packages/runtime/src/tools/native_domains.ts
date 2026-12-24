import type { ToolResult } from "../standard.js";
import { requireCatalogAction } from "./catalog.js";
import { textResult, type DomainAction, type DomainSpec } from "./router.js";
import type { MistyToolContext } from "./domains.js";

export const NATIVE_DOMAIN_NAMES = ["preview", "theme", "editor"] as const;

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
  properties: PropMap = {},
  signature?: string,
): DomainAction<MistyToolContext> {
  const spec = requireCatalogAction(domain, name);
  return {
    name,
    summary: spec.summary,
    ...(signature ? { signature } : {}),
    ...(spec.safety === "read" ? { readOnly: true } : {}),
    safety: spec.safety,
    inputSchema: {
      type: "object",
      properties,
      required: [...spec.required_fields],
      additionalProperties: false,
    },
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
    description: "Inspect workspace preview URLs and open a URL in the workspace preview pane.",
    actions: [
      nativeAction("preview", "list"),
      nativeAction("preview", "open", { url: { type: "string" } }, "(url)"),
    ],
  };

  const theme: DomainSpec<MistyToolContext> = {
    name: "theme",
    description: "Inspect and switch the Misty desktop appearance theme.",
    actions: [
      nativeAction("theme", "get"),
      nativeAction("theme", "set", { theme: { type: "string" } }, "(theme)"),
    ],
  };

  const editor: DomainSpec<MistyToolContext> = {
    name: "editor",
    description: "Open files in Misty Editor.",
    actions: [
      nativeAction(
        "editor",
        "open",
        { path: { type: "string" }, line: { type: "number" } },
        "(path, line?)",
      ),
    ],
  };

  return [preview, theme, editor];
}
