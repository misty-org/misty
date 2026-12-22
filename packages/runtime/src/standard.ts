export type JsonSchema = { [key: string]: unknown };

export type ContentPart =
  | { type: "text"; text: string }
  | { type: "image"; data: string; mimeType: string };
export interface ToolResult {
  content: ContentPart[];
  structuredContent?: { [key: string]: unknown };
  isError?: boolean;
}
export function toolResult(structured: { [key: string]: unknown }): ToolResult {
  return { content: [{ type: "text", text: JSON.stringify(structured) }], structuredContent: structured };
}
