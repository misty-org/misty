import { useMemo, useRef } from "react";
import { Ellipsis } from "lucide-react";
import { useNavigate } from "react-router-dom";
import {
  Button,
  ChoiceGroup,
  DropdownMenu,
  DropdownMenuContent,
  EmptyState,
  FramedBar,
  MenuTrigger,
  Meter,
  PaneLoading,
  Text,
} from "@misty-ui/desktop";
import { resumeSwarm, swarmState, type SwarmDetails } from "@misty/work/build/swarms";
import { useCurrentDeviceId } from "@/features/account/remoteDevices";
import {
  buildThreadPath,
  useBuildThreads,
  type BuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import { chatHost } from "@/desktop/shell/DesktopLayout/build-page/list/chatFacts";
import { useOnScreen } from "@/desktop/shell/DesktopLayout/build-page/machine/useMachine";
import { SwarmAsks } from "./SwarmAsks";
import { SwarmItems, stopWholeSwarm } from "./SwarmItems";
import { SwarmNotes } from "./SwarmNotes";
import { SwarmPlan } from "./SwarmPlan";
import { SwarmResults } from "./SwarmResults";
import { SwarmSettings } from "./SwarmSettings";
import { swarmLine } from "./swarmWords";
import { useSwarmView } from "./swarmPart";
import {
  swarmOfChat,
  useChatSwarm,
  useSwarmAction,
  useSwarmRead,
  useSwarms,
  type ChatSwarm,
} from "./useSwarms";

/** Where the swarm stands, over every part of the tool, and the way to stop all of it. */
function Head({
  swarm,
  act,
  place,
}: {
  swarm: SwarmDetails;
  act: ReturnType<typeof useSwarmAction>["act"];
  place: ChatSwarm;
}) {
  const running = swarm.state === "running";
  const over = swarm.state === "stopped" || swarm.state === "finished";
  return (
    <div className="grid gap-1.5 px-3 pt-1 pb-3">
      <div className="flex min-w-0 items-center gap-2">
        <div className="grid min-w-0 flex-1 gap-px">
          <Text size="control" weight="medium" tone="bright">
            {swarm.title}
          </Text>
          <Text size="meta" tone="muted" wrap>
            {swarmLine(
              swarm,
              running && swarm.parts
                ? `${swarm.taken} of ${swarm.setup.max_running} places taken`
                : undefined,
            )}
          </Text>
        </div>
        {over || swarm.state === "paused" ? (
          swarm.at_limit ? (
            <Button
              size="sm"
              variant="secondary"
              onClick={() => useSwarmView.setState({ view: "settings" })}
            >
              Raise limit
            </Button>
          ) : (
            <Button
              size="sm"
              variant="secondary"
              onClick={() => void act(() => resumeSwarm({ swarm: place.swarm }, place.host))}
            >
              Let it go on
            </Button>
          )
        ) : (
          <Button size="sm" variant="secondary" onClick={() => void stopWholeSwarm(act, place)}>
            Stop all
          </Button>
        )}
      </div>
      {swarm.token_limit ? (
        <Meter label="Tokens used" share={Math.min(1, swarm.tokens / swarm.token_limit)} />
      ) : null}
      {swarm.why && !running ? (
        <Text size="meta" tone="muted" wrap>
          {swarm.why}
        </Text>
      ) : null}
    </div>
  );
}

function Whole({ scope, thread, place }: { scope: string; thread: BuildThread; place: ChatSwarm }) {
  const { host, swarm: id } = place;
  const root = useRef<HTMLDivElement>(null);
  const seen = useOnScreen(root);
  const view = useSwarmView((state) => state.view);
  const navigate = useNavigate();
  const {
    data: swarm,
    error,
    refresh,
  } = useSwarmRead(place, seen ? "state" : null, () => swarmState({ swarm: id }, host));
  const { act } = useSwarmAction(host, refresh);
  const swarms = useSwarms(host);
  const threads = useBuildThreads(scope);
  const deviceId = useCurrentDeviceId();
  const joinable = useMemo(
    () =>
      threads.filter(
        (other) =>
          other.started &&
          other.folderId === thread.folderId &&
          chatHost(other, deviceId) === host &&
          !swarmOfChat(swarms, other.id, host),
      ),
    [deviceId, host, swarms, thread.folderId, threads],
  );
  const openChat = (conversation: string) => {
    if (conversation !== thread.id) navigate(buildThreadPath(conversation));
  };
  const waiting = swarm?.needs_you ?? place.brief.needs_you;

  const body = () => {
    if (!swarm)
      return (
        <PaneLoading
          label="Opening the swarm"
          what="the swarm"
          error={error}
          onRetry={() => void refresh()}
        />
      );
    switch (view) {
      case "plan":
        return (
          <SwarmPlan
            place={place}
            swarm={swarm}
            onOpenChat={openChat}
            onChanged={() => void refresh()}
          />
        );
      case "asks":
        return (
          <SwarmAsks
            place={place}
            swarm={swarm}
            live={seen}
            onOpenChat={openChat}
            onAnswered={() => void refresh()}
          />
        );
      case "notes":
        return <SwarmNotes place={place} live={seen} />;
      case "result":
        return <SwarmResults place={place} swarm={swarm} live={seen} />;
      case "settings":
        return (
          <SwarmSettings
            scope={scope}
            place={place}
            swarm={swarm}
            live={seen}
            onChanged={refresh}
          />
        );
    }
  };

  return (
    <div ref={root} className="flex h-full min-h-0 min-w-0 flex-1 flex-col">
      <FramedBar
        size="tools"
        aria-label="Swarm"
        start={
          <ChoiceGroup
            label="Part"
            size="sm"
            value={view}
            options={[
              { value: "plan", label: "Plan" },
              { value: "asks", label: waiting ? `For you (${waiting})` : "For you" },
              { value: "notes", label: "Notes" },
              { value: "result", label: "Result" },
              { value: "settings", label: "Settings" },
            ]}
            onChange={(next) => useSwarmView.setState({ view: next })}
          />
        }
      >
        <DropdownMenu>
          <MenuTrigger iconOnly icon={Ellipsis} label="Swarm actions" />
          <DropdownMenuContent align="end">
            <SwarmItems place={place} swarm={swarm ?? place.brief} act={act} joinable={joinable} />
          </DropdownMenuContent>
        </DropdownMenu>
      </FramedBar>
      {swarm ? <Head swarm={swarm} act={act} place={place} /> : null}
      <div className="flex min-h-0 flex-1 flex-col overflow-y-auto px-3 pb-3">{body()}</div>
    </div>
  );
}

/** Everything about the swarm a chat belongs to, in the Toolkit beside the chat. */
export function SwarmPane({ scope, thread }: { scope: string; thread: BuildThread }) {
  const host = chatHost(thread, useCurrentDeviceId());
  const place = useChatSwarm(thread.id, host);
  if (!place)
    return (
      <EmptyState
        title={
          host === undefined
            ? "The computer this swarm runs on is offline"
            : "This chat isn’t in a swarm"
        }
      />
    );
  return <Whole key={place.swarm} scope={scope} thread={thread} place={place} />;
}
