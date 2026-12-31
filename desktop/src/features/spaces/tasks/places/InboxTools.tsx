import {
  Activity,
  Box,
  CircleDot,
  CircleUserRound,
  SignalHigh,
  SlidersHorizontal,
  type LucideIcon,
} from "lucide-react";
import {
  Button,
  CollectionFilterMenu,
  IconButton,
  OptionSelect,
  Popover,
  PopoverActions,
  PopoverBody,
  PopoverContent,
  PopoverTrigger,
  PriorityMark,
  SettingsRow,
  Switch,
  TaskStatusMark,
  type MenuIcon,
} from "@misty-ui/desktop";
import {
  defaultInboxLook,
  inboxChoices,
  inboxNarrowed,
  inboxSubjectNames,
  type InboxFrom,
  type InboxLook,
  type InboxSubject,
} from "@misty/work/tasks/inboxLook";
import { who } from "@misty/work/tasks/taskActivity";
import type { TaskPriority, TaskStatus } from "@misty/work/tasks/taskTypes";
import { TaskPersonFace } from "@/features/spaces/tasks/TaskFace";
import { ProjectMark } from "@/features/spaces/tasks/ToneIcon";
import type { TasksPageState } from "@/features/spaces/tasks/useTasksPageState";

const subjectIcons: Record<InboxSubject, LucideIcon> = {
  kind: Activity,
  from: CircleUserRound,
  project: Box,
  priority: SignalHigh,
  status: CircleDot,
};
const switches: readonly { key: "unreadFirst" | "read" | "snoozed"; label: string }[] = [
  { key: "unreadFirst", label: "Unread first" },
  { key: "read", label: "Show read" },
  { key: "snoozed", label: "Show snoozed" },
];

/** What narrows and orders the inbox. */
export function InboxTools({
  s,
  projectOf,
}: {
  s: TasksPageState;
  projectOf: InboxFrom["projectOf"];
}) {
  const { look, change, narrow } = s.inboxLook;
  const { inbox, projects } = s.work;
  const people = s.people.everyone;
  const projectWith = (id: string) => projects.find((project) => project.id === id);
  const from: InboxFrom = {
    projectOf,
    nameOf: (id) => who(people, id),
    projectName: (id) => projectWith(id)?.name ?? "A project",
  };
  const iconOf = (subject: InboxSubject, value: string): MenuIcon | undefined => {
    switch (subject) {
      case "from":
        return <TaskPersonFace userId={value} people={people} size="glyph" />;
      case "project":
        return <ProjectMark project={projectWith(value)} />;
      case "priority":
        return <PriorityMark priority={value as TaskPriority} bare />;
      case "status":
        return <TaskStatusMark status={value as TaskStatus} bare />;
      default:
        return undefined;
    }
  };
  const groups = (Object.keys(inboxSubjectNames) as InboxSubject[])
    .map((subject) => {
      const picked = look.only[subject] ?? [];
      return {
        label: inboxSubjectNames[subject],
        icon: subjectIcons[subject],
        submenu: true,
        value: "",
        onChange: () => undefined,
        options: inboxChoices(inbox, subject, look, from).map((choice) => ({
          ...choice,
          icon: iconOf(subject, choice.value),
        })),
        picked,
        onToggle: (value: string, on: boolean) =>
          narrow(subject, on ? [...picked, value] : picked.filter((item) => item !== value)),
      };
    })
    .filter((group) => group.options.length);
  const { only: _only, ...plain } = defaultInboxLook;
  const changed = (Object.keys(plain) as (keyof typeof plain)[]).some(
    (key) => look[key] !== plain[key],
  );
  return (
    <>
      {groups.length ? (
        <CollectionFilterMenu
          label="Filter"
          shortcut="F"
          open={s.filterOpen}
          onOpenChange={s.setFilterOpen}
          active={inboxNarrowed(look)}
          onReset={() => change({ only: {} })}
          groups={groups}
        />
      ) : null}
      <Popover open={s.displayOpen} onOpenChange={s.setDisplayOpen}>
        <PopoverTrigger asChild>
          <IconButton label="Display" shortcut="⇧V" variant={changed ? "secondary" : undefined}>
            <SlidersHorizontal />
          </IconButton>
        </PopoverTrigger>
        <PopoverContent aria-label="Display" align="end">
          <PopoverBody>
            <div className="grid min-w-0 gap-1">
              <SettingsRow compact label="Ordering">
                <OptionSelect
                  aria-label="Ordering"
                  value={look.oldestFirst ? "oldest" : "newest"}
                  options={[
                    { value: "newest", label: "Newest" },
                    { value: "oldest", label: "Oldest" },
                  ]}
                  onValueChange={(order) => change({ oldestFirst: order === "oldest" })}
                />
              </SettingsRow>
              {switches.map(({ key, label }) => (
                <SettingsRow key={key} compact label={label}>
                  <Switch
                    aria-label={label}
                    checked={look[key]}
                    onCheckedChange={(on) => change({ [key]: on } as Partial<InboxLook>)}
                  />
                </SettingsRow>
              ))}
            </div>
          </PopoverBody>
          {changed ? (
            <PopoverActions>
              <Button variant="quiet" size="sm" onClick={() => change(plain)}>
                Reset
              </Button>
            </PopoverActions>
          ) : null}
        </PopoverContent>
      </Popover>
    </>
  );
}
