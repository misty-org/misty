import { useState } from "react";
import {
  CommandPalette,
  CommandPaletteInput,
  CommandPaletteItem,
  CommandPaletteList,
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  Kbd,
  ListRow,
  RowGroupSection,
  RowGroupStack,
  SearchField,
  Separator,
  Text,
  projectIcons,
} from "@misty/ui";
import type { ProjectSetup, SpaceProject } from "./task_types";

type Shortcut = { label: string; keys: string[] };

const shortcutGroups: { title: string; items: Shortcut[] }[] = [
  {
    title: "General",
    items: [
      { label: "Search tasks", keys: ["/", "⌘F"] },
      { label: "Keyboard shortcuts", keys: ["?", "⌘/"] },
      { label: "Display options", keys: ["⇧V"] },
    ],
  },
  {
    title: "Go to",
    items: [
      { label: "Home", keys: ["G then H"] },
      { label: "My tasks", keys: ["G then M"] },
      { label: "Labels", keys: ["G then L"] },
      { label: "Project settings", keys: ["G then S"] },
      { label: "Tasks", keys: ["G then A"] },
      { label: "Backlog", keys: ["G then B"] },
      { label: "Project 1 to 9", keys: ["⌃⇧1–9"] },
      { label: "Open a task", keys: ["O then I"] },
      { label: "Open a project", keys: ["O then P"] },
    ],
  },
  {
    title: "Create",
    items: [
      { label: "New task", keys: ["C"] },
      { label: "New project", keys: ["N then P"] },
    ],
  },
  {
    title: "Views",
    items: [
      { label: "Board or list", keys: ["⌘B"] },
      { label: "List", keys: ["V then L"] },
      { label: "Board", keys: ["V then B"] },
      { label: "Calendar", keys: ["V then C"] },
      { label: "Timeline", keys: ["V then G"] },
    ],
  },
  {
    title: "List and board",
    items: [
      { label: "Next task", keys: ["J", "↓"] },
      { label: "Previous task", keys: ["K", "↑"] },
      { label: "Column or subtasks to the left", keys: ["←"] },
      { label: "Column or subtasks to the right", keys: ["→"] },
      { label: "Peek", keys: ["Space"] },
      { label: "Open", keys: ["↩"] },
      { label: "Pick", keys: ["X"] },
      { label: "Pick the whole group", keys: ["⌘⌥A"] },
      { label: "Pick all", keys: ["⌘A"] },
      { label: "Move up", keys: ["⌥↑"] },
      { label: "Move down", keys: ["⌥↓"] },
      { label: "Move to the top", keys: ["⌥⇧↑"] },
      { label: "Move to the bottom", keys: ["⌥⇧↓"] },
      { label: "Move to the column before", keys: ["⌥←"] },
      { label: "Move to the column after", keys: ["⌥→"] },
      { label: "Fold the group", keys: ["T"] },
      { label: "Fold every group", keys: ["⌥T"] },
    ],
  },
  {
    title: "Tasks",
    items: [
      { label: "Status", keys: ["S"] },
      { label: "Priority", keys: ["P"] },
      { label: "Assignee", keys: ["A"] },
      { label: "Assign to me", keys: ["I"] },
      { label: "Labels", keys: ["L"] },
      { label: "Due date", keys: ["⇧D"] },
      { label: "Clear due date", keys: ["⌘⇧D"] },
      { label: "Rename", keys: ["⇧R"] },
      { label: "Edit description", keys: ["⌃⇧I"] },
      { label: "Comment", keys: ["⌃M"] },
      { label: "Add a link", keys: ["⌃L"] },
      { label: "Move to another project", keys: ["⌘⇧M"] },
      { label: "New subtask", keys: ["⌘⇧O"] },
      { label: "Set parent", keys: ["⌘⇧P"] },
      { label: "Open parent", keys: ["⌘⇧↑"] },
      { label: "Open first subtask", keys: ["⌘⇧↓"] },
      { label: "Blocked by", keys: ["M then B"] },
      { label: "Blocks", keys: ["M then X"] },
      { label: "Related to", keys: ["M then R"] },
      { label: "Copy key", keys: ["⌘."] },
      { label: "Copy link", keys: ["⌘⇧,"] },
      { label: "Copy branch name", keys: ["⌘⇧."] },
      { label: "Copy title", keys: ["⌘⇧'"] },
      { label: "Copy as Markdown", keys: ["⌘⌥C"] },
      { label: "Delete", keys: ["⌘⌫"] },
    ],
  },
  {
    title: "Filters",
    items: [
      { label: "Add a filter", keys: ["F"] },
      { label: "Remove the last filter", keys: ["⇧F"] },
      { label: "Clear filters", keys: ["⌥⇧F"] },
    ],
  },
];

export function TaskShortcutsDialog({ onClose }: { onClose(): void }) {
  const [query, setQuery] = useState("");
  const text = query.trim().toLowerCase();
  const groups = shortcutGroups
    .map((group) => ({
      ...group,
      items: group.items.filter(
        (item) =>
          !text ||
          item.label.toLowerCase().includes(text) ||
          group.title.toLowerCase().includes(text),
      ),
    }))
    .filter((group) => group.items.length);
  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : onClose())}>
      <DialogContent size="lg" layout="scroll">
        <DialogHeader>
          <DialogTitle>Keyboard shortcuts</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          <SearchField
            aria-label="Search shortcuts"
            placeholder="Search shortcuts"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            autoFocus
          />
          {groups.length ? (
            <RowGroupStack>
              {groups.map((group) => (
                <RowGroupSection key={group.title} title={group.title}>
                  {group.items.map((item) => (
                    <ListRow
                      key={item.label}
                      label={item.label}
                      trailing={
                        <span className="flex items-center gap-1">
                          {item.keys.map((key) => (
                            <Kbd key={key}>{key}</Kbd>
                          ))}
                        </span>
                      }
                    />
                  ))}
                </RowGroupSection>
              ))}
            </RowGroupStack>
          ) : (
            <Text size="meta" tone="muted">{`Nothing matches “${query.trim()}”`}</Text>
          )}
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}

export function ProjectJumpDialog({
  projects,
  setups,
  onPick,
  onClose,
}: {
  projects: SpaceProject[];
  setups: ProjectSetup[];
  onPick(projectId: string): void;
  onClose(): void;
}) {
  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : onClose())}>
      <DialogContent placement="top" aria-describedby={undefined}>
        <DialogTitle className="sr-only">Open a project</DialogTitle>
        <CommandPalette loop>
          <CommandPaletteInput placeholder="Open a project…" autoFocus className="px-5 pt-5 pb-4" />
          <Separator />
          <CommandPaletteList className="px-2 pt-1.5 pb-2">
            {projects.map((project) => {
              const icon = setups.find((setup) => setup.project_id === project.id)?.icon;
              const Glyph = icon ? projectIcons[icon] : undefined;
              return (
                <CommandPaletteItem
                  key={project.id}
                  value={`${project.name} ${project.key}`}
                  onSelect={() => {
                    onPick(project.id);
                    onClose();
                  }}
                >
                  {Glyph ? <Glyph aria-hidden /> : null}
                  <Text size="control">{project.name}</Text>
                  <Text size="meta" tone="muted">
                    {project.key}
                  </Text>
                </CommandPaletteItem>
              );
            })}
          </CommandPaletteList>
        </CommandPalette>
      </DialogContent>
    </Dialog>
  );
}
