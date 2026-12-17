import { Badge, SectionHeading, Text } from "@misty/ui";
import { useEnginesList } from "@/features/agents/engines/engines_api";
import {
  BOT_ROOM_ENGINES,
  BOT_ROOM_ENGINE_LABELS,
  describeProviderSupport,
} from "./provider_capabilities";

export function EngineSupportMatrix() {
  const { data: engines } = useEnginesList();
  const byId = new Map((engines ?? []).map((engine) => [engine.id, engine]));

  const rows = BOT_ROOM_ENGINES.map((id) => {
    const info = byId.get(id);
    return info
      ? describeProviderSupport(info)
      : {
          id,
          name: BOT_ROOM_ENGINE_LABELS[id],
          installed: false,
          liveMcpInspection: false,
          isolatedWorkerCheckout: false,
          privateBotRoom: false,
          privateAttachments: false,
        };
  });

  return (
    <div className="flex flex-col gap-2 rounded-lg border border-edge bg-surface-subtle/40 p-3">
      <SectionHeading title="Provider capabilities" />
      <div className="flex flex-col gap-1.5">
        {rows.map((row) => (
          <div
            key={row.id}
            className="flex items-center justify-between gap-2 rounded-md border border-edge/60 bg-surface px-2.5 py-1.5"
          >
            <div className="flex min-w-0 items-center gap-2">
              <Text size="meta" weight="medium">
                {row.name}
              </Text>
              <Badge tone={row.installed ? "green" : undefined}>
                {row.installed ? "Installed" : "Not installed"}
              </Badge>
            </div>
            <div className="flex shrink-0 items-center gap-1.5">
              {row.liveMcpInspection && <Badge tone="blue">MCP</Badge>}
              {row.isolatedWorkerCheckout && <Badge>Worktrees</Badge>}
              {row.privateBotRoom && <Badge>Bot rooms</Badge>}
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
