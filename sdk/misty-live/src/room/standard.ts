export type JsonSchema = { [key: string]: unknown };

export type ContentPart =
  | { type: "text"; text: string }
  | { type: "image"; data: string; mimeType: string };
export interface ToolResult {
  content: ContentPart[];
  structuredContent?: { [key: string]: unknown };
  isError?: boolean;
}
