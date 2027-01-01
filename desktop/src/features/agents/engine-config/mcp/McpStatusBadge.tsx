import { Badge } from "@misty-ui/desktop";
import type { McpToolsListResult } from "./types";

/** What the last check of a server found. */
export function McpStatusBadge({
  result,
  probing,
}: {
  result: McpToolsListResult | undefined;
  probing: boolean;
}) {
  if (probing) return <Badge tone="blue">Checking</Badge>;
  if (!result) return null;
  if (result.status === "connected") {
    return (
      <Badge tone="green">
        {result.toolCount === 1 ? "Connected, 1 tool" : `Connected, ${result.toolCount} tools`}
      </Badge>
    );
  }
  if (result.status === "needs_auth") {
    return <Badge tone="amber">Needs sign-in</Badge>;
  }
  return <Badge tone="red">Error</Badge>;
}
