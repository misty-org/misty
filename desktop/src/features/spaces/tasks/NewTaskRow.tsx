import { useEffect, useRef, useState } from "react";
import {
  Input,
  SearchablePicker,
  Surface,
  TaskChip,
  TaskStatusMark,
  Text,
  notify,
} from "@misty-ui/desktop";
import { teamOptions, type SpaceName } from "./TeamOptions";
import { failed } from "./taskErrors";
import { tasksAPI } from "./tasksApi";
import type { SpaceTask, TeamSetup, SpaceTeam, TaskStatus } from "@misty/core/tasks/taskTypes";

/** The most tasks one pasted list makes. */
const mostPasted = 50;

/** The lines of a pasted list, without its bullets, numbers and checkboxes. */
const pastedTitles = (text: string) =>
  text
    .split(/\r?\n/)
    .map((line) =>
      line
        .replace(/^\s*(?:(?:[-*•+]|\d+[.)])\s+)?(?:\[[ xX]?\]\s+)?/, "")
        .replace(/\s+/g, " ")
        .trim()
        .slice(0, 240),
    )
    .filter(Boolean);

/**
 * A task typed right where it goes. Enter makes it and leaves room for the next one, and leaving
 * the row keeps what was typed. An empty one is dropped.
 * A pasted list makes a task of each line.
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
  onAdd(title: string, teamId: string): Promise<SpaceTask>;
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
  const addEach = async (titles: readonly string[]) => {
    const made: SpaceTask[] = [];
    try {
      for (const words of titles) made.push(await onAdd(words, chosen));
    } catch (error) {
      failed("Some of the list couldn't be added.")(error);
    }
    window.requestAnimationFrame(show);
    if (!made.length) return;
    notify({
      message: made.length === 1 ? "1 task added" : `${made.length} tasks added`,
      action: {
        label: "Undo",
        onSelect: () =>
          void Promise.all(
            made.map((task) => tasksAPI.updateTask(task.space_id, task.id, { archived: true })),
          ).catch(failed("The tasks couldn't be taken back.")),
      },
    });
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
        onPaste={(event) => {
          const titles = pastedTitles(event.clipboardData.getData("text/plain"));
          if (titles.length < 2) return;
          event.preventDefault();
          if (titles.length > mostPasted) {
            notify({ message: `Paste ${mostPasted} lines at most.`, tone: "error" });
            return;
          }
          void addEach(titles);
        }}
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
