import { useEffect, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import type { Room } from "livekit-client";
import {
  appIcons,
  Button,
  ComposerStatusRow,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  IconButton,
  MenuCheckItem,
} from "@misty/ui";
import {
  callAgents,
  kitOf,
  missingKit,
  missingKitLine,
  setActiveCallAgents,
  useComputerKit,
} from "@/features/agents";
import { useSpaceWindowStore } from "@/features/app-windows";
import { useSpeechSupport } from "@/features/voice";
import { CallAgents, type CallAgentView } from "./call_agents";
import type { ActiveCall } from "./call_store";

export interface CallAgentPart {
  rows: ReactNode;
  trigger: ReactNode;
  agents: CallAgentView[];
  remove?(id: string): void;
}

const none: CallAgentView[] = [];
const noSubscribe = () => () => undefined;

export function useCallAgent({
  room,
  call,
  key: given,
  others,
  nameOf,
}: {
  room: Room | null;
  call: ActiveCall;
  key?: Uint8Array<ArrayBuffer>;
  others: number;
  nameOf(identity: string): string;
}): CallAgentPart {
  const [session, setSession] = useState<CallAgents | null>(null);
  const key = given ?? call.key;

  const keyNow = useRef(key);
  keyNow.current = key;

  useEffect(() => {
    if (!room) return;
    const created = new CallAgents(room, keyNow.current);
    setSession(created);
    return () => {
      created.dispose();
      setSession(null);
    };
  }, [room]);

  useEffect(() => {
    session?.setKey(key);
  }, [session, key]);

  useEffect(() => {
    if (session) session.others = others;
  }, [session, others]);
  useEffect(() => {
    if (session) session.nameOf = nameOf;
  });

  const agents = useSyncExternalStore(
    session?.subscribe ?? noSubscribe,
    session?.agents ?? (() => none),
  );
  const live = call.state === "live";
  useEffect(() => {
    if (!session || !live) return;
    const handle = {
      bring: (profile: Parameters<CallAgents["bring"]>[0]) => session.bring(profile),
      has: (agentId: string) =>
        session.agents().some((agent) => agent.mine && agent.profile?.id === agentId),
    };
    setActiveCallAgents(handle);
    return () => setActiveCallAgents(null);
  }, [session, live]);
  const personal = useSpaceWindowStore((state) => state.personalSpaceId);
  const placeSpace = call.place.kind === "voice" ? call.place.spaceId : personal;

  const speech = useSpeechSupport();
  const profiles =
    speech?.speaking && speech.recognition
      ? callAgents().filter((profile) => !placeSpace || profile.space_id === placeSpace)
      : [];
  const AgentsIcon = appIcons.agents;
  const here = useComputerKit();
  const notReady = (profile: (typeof profiles)[number]) =>
    here ? missingKitLine(missingKit(kitOf(profile), profile.engine ?? "", here), here) : "";
  const busy = agents.filter(
    (agent) => agent.mine && (agent.state === "thinking" || agent.state === "working"),
  );
  const rows = busy.length ? (
    <>
      {busy.map((agent) => (
        <ComposerStatusRow
          key={agent.key}
          icon={AgentsIcon}
          label={agent.state === "thinking" ? "Thinking" : "Working"}
          actions={
            <Button
              variant="quiet"
              onClick={() => agent.profile && session?.stopTurn(agent.profile.id)}
            >
              Stop
            </Button>
          }
        >
          {agent.name}
        </ComposerStatusRow>
      ))}
    </>
  ) : null;
  const trigger = profiles.length ? (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <IconButton label="Agents" disabled={call.state !== "live" || !session}>
          <AgentsIcon />
        </IconButton>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" aria-label="Your agents">
        {profiles.map((profile) => (
          <MenuCheckItem
            key={profile.id}
            label={profile.name}
            disabled={Boolean(notReady(profile))}
            reason={notReady(profile) || undefined}
            checked={agents.some((agent) => agent.mine && agent.profile?.id === profile.id)}
            onCheckedChange={() => session?.toggle(profile)}
          />
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  ) : null;
  return { rows, trigger, agents, remove: (id) => session?.remove(id) };
}
