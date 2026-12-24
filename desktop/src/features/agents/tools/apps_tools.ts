import type { LocalToolHandler } from "./host";

export interface ActiveAccount {
  app: string;
  account: string;
  alias: string;
  status: string;
}

export interface AppsSearch {
  found: {
    results: {
      use_case: string;
      execution_guidance: string;
      recommended_plan_steps: string[];
      known_pitfalls: string[];
      primary_tool_slugs: string[];
      related_tool_slugs: string[];
      toolkits: string[];
      error?: string | null;
    }[];
    toolkit_connection_statuses: { toolkit: string }[];
    tool_schemas: Record<
      string,
      { toolkit: string; description: string; input_schema?: unknown; hasFullSchema: boolean }
    >;
  };
  accounts: ActiveAccount[];
}

/** Legacy brokered integration.* tools have been removed for good. */
export const appsTools: Record<string, LocalToolHandler> = {};
