import type { DirectSpaceClients } from "../api_client.js";
import type { ToolResult } from "../standard.js";
import { requireCatalogAction } from "./catalog.js";
import type { MistyToolContext } from "./domains.js";
import type { DomainAction } from "./router.js";

export const str = (input: Record<string, unknown>, key: string): string =>
  String(input[key] ?? "").trim();
export const optStr = (input: Record<string, unknown>, key: string): string | undefined =>
  typeof input[key] === "string" && input[key].trim() ? input[key].trim() : undefined;
export const optNum = (input: Record<string, unknown>, key: string): number | undefined =>
  typeof input[key] === "number" && Number.isFinite(input[key]) ? input[key] : undefined;
/** Words as they were given, blank ones too. */
export const text = (input: Record<string, unknown>, key: string): string | undefined =>
  typeof input[key] === "string" ? input[key] : undefined;
/** As `text`, where a null takes the value away. */
export const textOrNull = (
  input: Record<string, unknown>,
  key: string,
): string | null | undefined => (input[key] === null ? null : text(input, key));
export const optBool = (input: Record<string, unknown>, key: string): boolean | undefined =>
  typeof input[key] === "boolean" ? input[key] : undefined;

export function requireClients(ctx: MistyToolContext, spaceId?: string): DirectSpaceClients {
  if (!ctx.clients) throw new Error("No Misty server connection is configured for this tool call.");
  if (spaceId && ctx.clients.forSpace) return ctx.clients.forSpace(spaceId);
  return ctx.clients;
}

export function catalogAction(
  domain: string,
  name: string,
  properties: Record<string, unknown>,
  execute: (
    input: Record<string, unknown>,
    ctx: MistyToolContext,
  ) => Promise<ToolResult> | ToolResult,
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
    execute,
  };
}
