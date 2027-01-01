import type { ShortcutsDialogGroup } from "@misty-ui/desktop";

export const canvasShortcuts: ShortcutsDialogGroup[] = [
  {
    title: "Workflow",
    items: [
      { label: "Run or stop", keys: ["⌘↩"] },
      { label: "Add a block", keys: ["A"] },
      { label: "Find and replace", keys: ["⌘F"] },
      { label: "Tidy up", keys: ["⇧L"] },
      { label: "Undo", keys: ["⌘Z"] },
      { label: "Redo", keys: ["⇧⌘Z"] },
      { label: "Keyboard shortcuts", keys: ["?"] },
    ],
  },
  {
    title: "View",
    items: [
      { label: "Show everything", keys: ["⇧1", "⇧⌘F"] },
      { label: "Show what is selected", keys: ["⇧2"] },
      { label: "Move with a drag", keys: ["H"] },
      { label: "Select with a drag", keys: ["V"] },
    ],
  },
  {
    title: "Blocks",
    items: [
      { label: "Select all", keys: ["⌘A"] },
      { label: "Select nothing", keys: ["Esc"] },
      { label: "Copy", keys: ["⌘C"] },
      { label: "Cut", keys: ["⌘X"] },
      { label: "Paste", keys: ["⌘V"] },
      { label: "Duplicate", keys: ["⌘D"] },
      { label: "Rename", keys: ["F2"] },
      { label: "Turn on or off", keys: ["E"] },
      { label: "Lock or unlock", keys: ["L"] },
      { label: "Move a little", keys: ["↑", "↓", "←", "→"] },
      { label: "Move further", keys: ["⇧ and an arrow"] },
      { label: "Delete", keys: ["⌫"] },
    ],
  },
];
