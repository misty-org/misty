import { MessageSquarePlus, Pause, Pin, PinOff, Play, Square, Ungroup } from "lucide-react";
import { MenuItem, MenuSeparator, MenuSubmenu } from "@misty-ui/desktop";
import {
  addSwarmChat,
  arrangeSwarm,
  bringSwarmTogether,
  pauseSwarm,
  resumeSwarm,
  stopSwarm,
  takeSwarmApart,
  type SwarmBrief,
} from "@misty/work/build/swarms";
import type { BuildThread } from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import type { SwarmPlace, useSwarmAction } from "./useSwarms";

type Act = ReturnType<typeof useSwarmAction>["act"];

/** Ends all its chats at once. Bringing it back starts what wasn't finished, from where it was. */
export const stopWholeSwarm = (act: Act, { host, swarm }: SwarmPlace) =>
  act(() => stopSwarm({ swarm }, host), {
    message: "The swarm stopped, with all its chats",
    undo: () => resumeSwarm({ swarm }, host),
  });

/** What can be done with a whole swarm, in its tool's menu, its chat's and its row's. */
export function SwarmItems({
  place,
  swarm,
  act,
  joinable = [],
}: {
  place: SwarmPlace;
  swarm: SwarmBrief;
  act: Act;
  /** Chats of the same folder and computer that belong to no swarm. */
  joinable?: readonly BuildThread[];
}) {
  const { host, swarm: id } = place;
  const over = swarm.state === "stopped" || swarm.state === "finished";
  return (
    <>
      {swarm.state === "running" ? (
        <MenuItem
          icon={Pause}
          label="Pause"
          onSelect={() =>
            void act(() => pauseSwarm({ swarm: id }, host), {
              message: "Nothing new starts. What works now goes on to the end of its turn",
              undo: () => resumeSwarm({ swarm: id }, host),
            })
          }
        />
      ) : (
        <MenuItem
          icon={Play}
          label="Let it go on"
          disabled={swarm.at_limit}
          reason={swarm.at_limit ? "Raise its token limit first" : undefined}
          onSelect={() => void act(() => resumeSwarm({ swarm: id }, host))}
        />
      )}
      {over ? null : (
        <MenuItem
          icon={Square}
          label="Stop all chats"
          onSelect={() => void stopWholeSwarm(act, place)}
        />
      )}
      <MenuSeparator />
      <MenuItem
        icon={swarm.pinned ? PinOff : Pin}
        label={swarm.pinned ? "Unpin swarm" : "Pin swarm"}
        onSelect={() => void act(() => arrangeSwarm({ swarm: id, pinned: !swarm.pinned }, host))}
      />
      {joinable.length && !over ? (
        <MenuSubmenu icon={MessageSquarePlus} label="Add a chat">
          {joinable.slice(0, 20).map((thread) => (
            <MenuItem
              key={thread.id}
              label={thread.title}
              onSelect={() =>
                void act(
                  () =>
                    addSwarmChat({ swarm: id, conversation: thread.id, title: thread.title }, host),
                  { message: `“${thread.title}” is in the swarm now` },
                )
              }
            />
          ))}
        </MenuSubmenu>
      ) : null}
      <MenuItem
        icon={Ungroup}
        label="Take the swarm apart"
        onSelect={() =>
          void act(() => takeSwarmApart({ swarm: id }, host), {
            message: "Its chats are ordinary chats now",
            undo: () => bringSwarmTogether({ swarm: id }, host),
          })
        }
      />
    </>
  );
}
