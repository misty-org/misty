import { Badge, Button, Text } from "@misty/ui";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { usePrivateRequests } from "@/features/spaces/chat/private_requests_store";

export function DelegationStatusCards({
  spaceId,
  conversationId,
}: {
  spaceId: string;
  conversationId?: string;
}) {
  const entries = usePrivateRequests((state) => state.entries);
  const matching = Object.values(entries).filter(
    (entry) =>
      entry.spaceId === spaceId &&
      (!conversationId || !entry.conversationId || entry.conversationId === conversationId),
  );
  if (matching.length === 0) return null;

  return (
    <div className="mx-4 my-2 flex flex-col gap-2">
      {matching.map((entry) => (
        <div
          key={entry.id}
          className="flex items-center justify-between gap-3 rounded-lg border border-edge bg-surface-subtle/30 px-3 py-2"
        >
          <div className="flex min-w-0 flex-1 flex-col gap-0.5">
            <div className="flex items-center gap-2">
              <Text size="control" weight="medium">
                Delegated to {entry.agent.agent_name}
              </Text>
              <Badge
                tone={
                  entry.status === "review"
                    ? "amber"
                    : entry.status === "running"
                      ? "blue"
                      : undefined
                }
              >
                {entry.status === "review"
                  ? "Ready to review"
                  : entry.status === "running"
                    ? "Running in Work"
                    : "Draft"}
              </Badge>
            </div>
            <Text size="caption" tone="muted">
              {entry.prompt}
            </Text>
          </div>
          <Button
            size="sm"
            variant="secondary"
            onClick={() =>
              requestOpenRoute(
                `/work?handoff=${encodeURIComponent(entry.id)}&space=${encodeURIComponent(entry.spaceId)}`,
                false,
              )
            }
          >
            Open in Work
          </Button>
        </div>
      ))}
    </div>
  );
}
