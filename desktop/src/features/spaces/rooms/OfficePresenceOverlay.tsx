import type { OtPeer } from "@misty/runtime";
import { AgentPulse, Button, Surface, Text, Tooltip } from "@misty/ui";
import { FastForward } from "lucide-react";
import { personColor } from "@/shared/lib/person_tone";
import { useAgentPaceStore } from "./agent_pace";
import { RoomPresence } from "./RoomBar";
import type { RoomPerson } from "./room_presence";

function toRoomPeople(peers: OtPeer[]): RoomPerson[] {
  const out: RoomPerson[] = [];
  for (const peer of peers) {
    const id = peer.identity?.agent?.id ?? peer.identity?.user_id ?? String(peer.clientId);
    const name = peer.identity?.agent?.name ?? peer.identity?.name ?? "Collaborator";
    out.push({
      key: `${peer.clientId}:${id}`,
      name,
      color: personColor(id),
      userId: peer.identity?.user_id ?? undefined,
      agentId: peer.identity?.agent?.id,
    });
  }
  return out;
}

export function OfficePresenceOverlay({
  spaceId,
  artifactId,
  peers,
}: {
  spaceId: string;
  artifactId?: string;
  peers: OtPeer[];
}) {
  const activeWork = useAgentPaceStore((state) =>
    artifactId ? state.activeByArtifact[artifactId] : undefined,
  );
  const paceMode = useAgentPaceStore((state) => state.mode);
  const togglePace = useAgentPaceStore((state) => state.toggleMode);
  const people = toRoomPeople(peers);
  const activeList = activeWork ?? [];
  const activeTones = activeList.map((w) => w.tone);
  const primary = activeList[0];

  if (!people.length && !activeList.length) return null;

  return (
    <>
      {activeTones.length ? <AgentPulse kind="glow" tones={activeTones} className="z-30" /> : null}
      <div className="pointer-events-auto absolute top-2 right-3 z-40 flex items-center gap-2">
        {primary ? (
          <Surface
            tone="card"
            edge="hairline"
            radius="full"
            className="flex items-center gap-2 px-3 py-1"
          >
            <span
              className="size-2 shrink-0 rounded-full animate-pulse"
              style={{ backgroundColor: `var(--color-tone-${primary.tone})` }}
            />
            <Text as="span" bare size="caption" tone="default" className="font-medium">
              {primary.name}
            </Text>
            <Text as="span" size="caption" tone="muted" className="max-w-48">
              {primary.detail}
            </Text>
            {paceMode === "human" ? (
              <Tooltip content="Fast forward agent edits">
                <Button size="sm" variant="quiet" icon={FastForward} onClick={togglePace}>
                  Fast
                </Button>
              </Tooltip>
            ) : null}
          </Surface>
        ) : null}
        {people.length ? (
          <Surface tone="card" edge="hairline" radius="full" className="px-2 py-1">
            <RoomPresence spaceId={spaceId} people={people} />
          </Surface>
        ) : null}
      </div>
    </>
  );
}
