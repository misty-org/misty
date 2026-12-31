import type { ShortcutsDialogGroup } from "@misty-ui/desktop";

export const calendarShortcuts: ShortcutsDialogGroup[] = [
  {
    title: "Calendar",
    items: [
      { label: "New item", keys: ["C"] },
      { label: "Search", keys: ["/", "⌘F"] },
      { label: "Show or hide the sidebar", keys: ["`"] },
      { label: "Close what is open", keys: ["Esc"] },
      { label: "Keyboard shortcuts", keys: ["?"] },
    ],
  },
  {
    title: "Moving around",
    items: [
      { label: "Go to today", keys: ["T"] },
      { label: "Go to a date", keys: ["."] },
      { label: "Previous or next", keys: ["←", "→"] },
    ],
  },
  {
    title: "View",
    items: [
      { label: "Day", keys: ["D", "1"] },
      { label: "Several days", keys: ["2", "–", "6"] },
      { label: "Week", keys: ["W", "0"] },
      { label: "Month", keys: ["M"] },
      { label: "Taller hours", keys: ["+"] },
      { label: "Shorter hours", keys: ["−"] },
    ],
  },
  {
    title: "Items",
    items: [
      { label: "Pick several", keys: ["⇧ click"] },
      { label: "Copy", keys: ["⌘C"] },
      { label: "Cut", keys: ["⌘X"] },
      { label: "Paste", keys: ["⌘V"] },
      { label: "Duplicate", keys: ["⌘D"] },
      { label: "Delete", keys: ["⌫"] },
    ],
  },
];
