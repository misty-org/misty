import { useEffect, useRef, useState } from "react";
import {
  Input,
  SearchablePicker,
  Surface,
  TaskChip,
  TaskStatusMark,
  Text,
  notify,
} from "@misty/ui";
import { teamOptions, type SpaceName } from "./TeamOptions";
import type { TeamSetup, SpaceTeam, TaskStatus } from "@misty/work/tasks/task_types";

/**
 * A task typed right where it goes. Enter makes it and leaves room for the next one, and leaving
 * the row keeps what was typed. An empty one is dropped.
 */
export function NewTaskRow({
  status,
  teamId,
  teams,
  setups,
  spaces,
  fixed,
  onAdd,
  onDone,
}: {
  status: TaskStatus;
  teamId: string;
  teams: readonly SpaceTeam[];
  setups: readonly TeamSetup[];
  spaces: readonly SpaceName[];
  /** The group or the page already says which team it is. */
  fixed: boolean;
  onAdd(title: string, teamId: string): Promise<unknown>;
  onDone(): void;
}) {
  const [title, setTitle] = useState("");
  const [chosen, setChosen] = useState(teamId);
  const [picking, setPicking] = useState(false);
  const row = useRef<HTMLDivElement>(null);
  const show = () => row.current?.scrollIntoView?.({ block: "nearest" });
  useEffect(() => {
    show();
  }, []);
  const team = teams.find((item) => item.id === chosen);
  const add = async () => {
    const words = title.replace(/\s+/g, " ").trim();
    if (!words) return true;
    setTitle("");
    try {
      await onAdd(words, chosen);
      window.requestAnimationFrame(show);
      return true;
    } catch (error) {
      setTitle(words);
      notify({
        message: error instanceof Error ? error.message : "The task couldn't be made.",
        tone: "error",
      });
      return false;
    }
  };
  return (
    <Surface
      ref={row}
      tone="none"
      edge="hairline"
      radius="lg"
      data-reorder-ignore
      className="flex w-full min-w-0 items-center gap-2 px-2 py-1"
      onBlur={(event) => {
        if (picking || row.current?.contains(event.relatedTarget as Node | null)) return;
        void add().then((kept) => {
          if (kept) onDone();
        });
      }}
    >
      <TaskStatusMark status={status} bare />
      <Input
        variant="bare"
        autoFocus
        value={title}
        maxLength={240}
        placeholder="Task title"
        aria-label="New task"
        onChange={(event) => setTitle(event.target.value)}
        onKeyDown={(event) => {
          if (event.nativeEvent.isComposing) return;
          if (event.key === "Enter") {
            event.preventDefault();
            void add();
          } else if (event.key === "Escape") {
            event.preventDefault();
            event.stopPropagation();
            setTitle("");
            onDone();
          }
        }}
      />
      {fixed || teams.length < 2 ? null : (
        <SearchablePicker
          label="Team"
          value={chosen}
          options={teamOptions(teams, setups, spaces)}
          searchLabel="Search teams"
          emptyLabel="No teams match"
          onOpen={() => setPicking(true)}
          onPick={(id) => {
            setChosen(id);
            setPicking(false);
            window.requestAnimationFrame(() => row.current?.querySelector("input")?.focus());
          }}
          align="end"
          trigger={
            <TaskChip label="Team">
              <Text size="meta" tone="muted">
                {team?.name ?? "Pick a team"}
              </Text>
            </TaskChip>
          }
        />
      )}
    </Surface>
  );
}
