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
  MenuIconSlot,
  OverflowFadeText,
} from "@misty/ui";
import type { PlaceChoice } from "./TaskCommandPlaces";

type Shortcut = { label: string; keys: string[] };

const shortcutGroups: { title: string; items: Shortcut[] }[] = [
  {
    title: "General",
    items: [
      { label: "Find anything", keys: ["/"] },
      { label: "Search the list", keys: ["⌘F"] },
      { label: "Everything you can do", keys: ["."] },
      { label: "Undo", keys: ["⌘Z"] },
      { label: "Display options", keys: ["⇧V"] },
      { label: "Breakdown", keys: ["⌘I"] },
      { label: "Keyboard shortcuts", keys: ["?", "⌘/"] },
    ],
  },
  {
    title: "Go to",
    items: [
      { label: "Inbox", keys: ["G then I"] },
      { label: "My tasks", keys: ["G then M"] },
      { label: "Reviews", keys: ["G then R"] },
      { label: "Calendar", keys: ["G then D"] },
      { label: "Home", keys: ["G then H"] },
      { label: "Projects", keys: ["G then P"] },
      { label: "Views", keys: ["G then V", "G then U"] },
      { label: "Labels", keys: ["G then L"] },
      { label: "The team's active tasks", keys: ["G then A"] },
      { label: "The team's backlog", keys: ["G then B"] },
      { label: "All of the team's tasks", keys: ["G then E"] },
      { label: "Triage", keys: ["G then T"] },
      { label: "Current cycle", keys: ["G then C"] },
      { label: "Next cycle", keys: ["G then W"] },
      { label: "Team settings", keys: ["G then S"] },
      { label: "Team 1 to 9", keys: ["⌃⇧1–9"] },
      { label: "Find a task", keys: ["O then I"] },
      { label: "Open a team", keys: ["O then T"] },
      { label: "Open a project", keys: ["O then P"] },
      { label: "Open a view", keys: ["O then V"] },
      { label: "Open a cycle", keys: ["O then C"] },
    ],
  },
  {
    title: "Create",
    items: [
      { label: "New task", keys: ["C"] },
      { label: "New project", keys: ["N then P"] },
      { label: "New team", keys: ["N then T"] },
      { label: "New view of this list", keys: ["⌥V"] },
    ],
  },
  {
    title: "Inbox",
    items: [
      { label: "Next", keys: ["J", "↓"] },
      { label: "Previous", keys: ["K", "↑"] },
      { label: "Read or unread", keys: ["U"] },
      { label: "Mark all as read", keys: ["⌥U"] },
      { label: "Snooze", keys: ["H"] },
      { label: "Delete", keys: ["⌫"] },
      { label: "Delete what's read", keys: ["⇧⌫"] },
    ],
  },
  {
    title: "Triage",
    items: [
      { label: "Accept", keys: ["1"] },
      { label: "Decline", keys: ["2"] },
      { label: "Mark as a duplicate", keys: ["3"] },
      { label: "Remind me later", keys: ["H"] },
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
      { label: "Tab 1 to 9", keys: ["⌥1–9"] },
      { label: "Show or hide the sidebar", keys: ["["] },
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
      { label: "Pick", keys: ["X", "⌘ click"] },
      { label: "Pick everything up to here", keys: ["⇧ click"] },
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
      { label: "Project", keys: ["⇧P"] },
      { label: "Milestone", keys: ["⇧M"] },
      { label: "Cycle", keys: ["⇧C"] },
      { label: "Estimate", keys: ["E", "⇧E"] },
      { label: "Remind me", keys: ["⇧H"] },
      { label: "Subscribe or unsubscribe", keys: ["⇧S"] },
      { label: "Rename", keys: ["⇧R"] },
      { label: "Edit description", keys: ["⌃⇧I"] },
      { label: "Comment", keys: ["⌃M"] },
      { label: "Add a link", keys: ["⌃L"] },
      { label: "Move to another team", keys: ["⌘⇧M"] },
      { label: "New subtask", keys: ["⌘⇧O"] },
      { label: "Set parent", keys: ["⌘⇧P"] },
      { label: "Open parent", keys: ["⌘⇧↑"] },
      { label: "Open first subtask", keys: ["⌘⇧↓"] },
      { label: "Blocked by", keys: ["M then B"] },
      { label: "Blocks", keys: ["M then X"] },
      { label: "Related to", keys: ["M then R"] },
      { label: "Duplicate of", keys: ["M then M"] },
      { label: "Add to or remove from favorites", keys: ["⌥F"] },
      { label: "Copy key", keys: ["⌘."] },
      { label: "Copy link", keys: ["⌘⇧,"] },
      { label: "Copy title", keys: ["⌘⇧'"] },
      { label: "Copy branch name", keys: ["⌘⇧."] },
      { label: "Copy as Markdown", keys: ["⌘⌥C"] },
      { label: "Copy as a prompt", keys: ["⌘⌥P"] },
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
        <DialogBody className="grid min-w-0 content-start gap-4">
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

/** Goes to one of many things by typing its name. */
export function JumpDialog({
  title,
  choices,
  onClose,
}: {
  title: string;
  choices: readonly PlaceChoice[];
  onClose(): void;
}) {
  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : onClose())}>
      <DialogContent placement="top" aria-describedby={undefined}>
        <DialogTitle className="sr-only">{title}</DialogTitle>
        <CommandPalette loop>
          <CommandPaletteInput placeholder={`${title}…`} autoFocus className="px-5 pt-5 pb-4" />
          <Separator />
          <CommandPaletteList className="max-h-96 px-2 pt-1.5 pb-2">
            {choices.map(({ id, label, icon, keywords, onPick }) => (
              <CommandPaletteItem
                key={id}
                value={id}
                keywords={[label, ...(keywords ?? [])]}
                onSelect={() => {
                  onClose();
                  onPick();
                }}
              >
                <MenuIconSlot icon={icon} />
                <OverflowFadeText className="flex-1">{label}</OverflowFadeText>
              </CommandPaletteItem>
            ))}
          </CommandPaletteList>
        </CommandPalette>
      </DialogContent>
    </Dialog>
  );
}
