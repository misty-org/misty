import { useMemo, useState } from "react";
import { FolderInput, Network } from "lucide-react";
import {
  MenuCheckItem,
  MenuSubmenu,
  NavGroupHeading,
  NavRowLabel,
  Pressable,
  RowActions,
  RowItem,
  RowTools,
  StateMark,
  Text,
  type StateMarkKind,
} from "@misty-ui/desktop";
import { arrangeSwarm, type ListedSwarm } from "@misty/work/build/swarms";
import type { BuildThread } from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import { SwarmItems } from "./SwarmItems";
import { swarmLine, swarmMark } from "./swarmWords";
import { useSwarmAction, useSwarms } from "./useSwarms";

const NONE: readonly ListedSwarm[] = [];

/** Pinned ones first, then the owner's order, then the newest. */
const ordered = (swarms: readonly ListedSwarm[]) =>
  [...swarms].sort(
    (a, b) =>
      Number(b.pinned) - Number(a.pinned) || a.position - b.position || b.created_at - a.created_at,
  );

/** The swarms of this computer that belong in the Build list, whose coordinator this window has. */
export function useListedSwarms(threads: readonly BuildThread[]): readonly ListedSwarm[] {
  const swarms = useSwarms(null) ?? NONE;
  return useMemo(() => {
    const chats = new Set(threads.map((thread) => thread.id));
    return ordered(
      swarms.filter((swarm) => swarm.state !== "apart" && chats.has(swarm.coordinator)),
    );
  }, [swarms, threads]);
}

/** A row for each swarm over the folders, in the owner's own sections and order. */
export function SwarmList({
  swarms,
  threads,
  onOpen,
}: {
  swarms: readonly ListedSwarm[];
  threads: readonly BuildThread[];
  onOpen(thread: BuildThread): void;
}) {
  const { act } = useSwarmAction(null);
  const [dragged, setDragged] = useState<string | null>(null);
  const [endedOpen, setEndedOpen] = useState(false);
  const isEnded = (swarm: ListedSwarm) =>
    !swarm.pinned && (swarm.state === "finished" || swarm.state === "stopped");
  const names = [...new Set(swarms.map((swarm) => swarm.section).filter(Boolean))].sort();
  const groups = ["", ...names].map((name) => ({
    name,
    swarms: swarms.filter((swarm) => !isEnded(swarm) && swarm.section === name),
  }));
  const ended = swarms.filter(isEnded);

  /** Puts one before another, and keeps the place of every one, so a new swarm starts at the top. */
  const move = (id: string, before: string) => {
    const order = swarms.map((swarm) => swarm.id).filter((item) => item !== id);
    const at = order.indexOf(before);
    order.splice(at < 0 ? order.length : at, 0, id);
    const section = swarms.find((swarm) => swarm.id === before)?.section ?? "";
    void act(async () => {
      for (const [index, swarm] of order.entries()) {
        const now = swarms.find((item) => item.id === swarm);
        const moved = swarm === id && now?.section !== section;
        if (now?.position !== index + 1 || moved)
          await arrangeSwarm({ swarm, position: index + 1, ...(moved ? { section } : {}) });
      }
    });
  };

  const row = (swarm: ListedSwarm) => {
    const thread = threads.find((item) => item.id === swarm.coordinator);
    if (!thread) return null;
    const mark: StateMarkKind | null = swarmMark(swarm);
    const line = swarmLine(swarm);
    return (
      <div
        key={swarm.id}
        draggable
        onDragStart={(event) => {
          event.dataTransfer.effectAllowed = "move";
          event.dataTransfer.setData("text/plain", swarm.title);
          setDragged(swarm.id);
        }}
        onDragOver={(event) => {
          if (dragged && dragged !== swarm.id) event.preventDefault();
        }}
        onDrop={(event) => {
          event.preventDefault();
          if (dragged && dragged !== swarm.id) move(dragged, swarm.id);
          setDragged(null);
        }}
        onDragEnd={() => setDragged(null)}
      >
        <RowItem hover="row" tone="chrome" className="group/nav-row">
          <Pressable
            type="button"
            aria-label={`${swarm.title}, ${line}`}
            className="flex min-w-0 flex-1 items-center gap-(--ui-row-gap) self-stretch text-left text-control after:absolute after:inset-0 after:rounded-md after:content-['']"
            onClick={() => onOpen(thread)}
          >
            <Network className="shrink-0" aria-hidden="true" />
            <NavRowLabel className="min-w-0 flex-1 text-meta">{swarm.title}</NavRowLabel>
            {swarm.parts ? (
              <Text as="span" bare size="micro" tone="muted" className="shrink-0 tabular-nums">
                {`${swarm.done}/${swarm.parts}`}
              </Text>
            ) : null}
            {mark ? <StateMark kind={mark} label={line} /> : null}
          </Pressable>
          <RowTools reveal="hover">
            <RowActions label={`${swarm.title} actions`} width="sm">
              {() => (
                <>
                  <SwarmItems place={{ host: null, swarm: swarm.id }} swarm={swarm} act={act} />
                  {names.length ? (
                    <MenuSubmenu icon={FolderInput} label="Section">
                      {["", ...names].map((name) => (
                        <MenuCheckItem
                          key={name}
                          label={name || "None"}
                          checked={swarm.section === name}
                          closeOnSelect
                          onCheckedChange={() =>
                            void act(() => arrangeSwarm({ swarm: swarm.id, section: name }))
                          }
                        />
                      ))}
                    </MenuSubmenu>
                  ) : null}
                </>
              )}
            </RowActions>
          </RowTools>
        </RowItem>
      </div>
    );
  };

  return (
    <section aria-label="Swarms" className="flex flex-col pb-1.5">
      {groups.map(({ name, swarms: shown }) =>
        shown.length ? (
          <div key={name} className="flex flex-col">
            <NavGroupHeading
              name={name || "Swarms"}
              count={shown.length}
              className="px-(--ui-row-inset) opacity-70"
            />
            {shown.map(row)}
          </div>
        ) : null,
      )}
      {ended.length ? (
        <div className="flex flex-col">
          <NavGroupHeading
            name="Ended swarms"
            count={ended.length}
            collapsible={{ open: endedOpen, onToggle: () => setEndedOpen(!endedOpen) }}
            className="px-(--ui-row-inset) opacity-70"
          />
          {endedOpen ? ended.map(row) : null}
        </div>
      ) : null}
    </section>
  );
}
