import type { TourStep } from "@misty/ui";

export const utilityTours = {
  search: {
    label: "Search tour",
    steps: [
      {
        target: "search-input",
        title: "Find anything",
        body: "Type to find a chat, a doc, a file, a setting or something to do.",
      },
      {
        target: "search-list",
        title: "Open it",
        body: "Your recent things show here. Press return to open one.",
      },
      {
        target: "search-hints",
        title: "Shortcuts",
        body: "Start with @ to talk to an agent, / to run a command, or # to look only in this Space.",
      },
    ],
  },
  "add-sources": {
    label: "Add sources tour",
    steps: [
      {
        target: "sources-research",
        title: "Let your AI look",
        body: "Type a topic and your AI finds good pages to learn from.",
      },
      {
        target: "sources-kinds",
        title: "Bring your own",
        body: "Add files from your computer, links to pages or videos, or text you've copied.",
      },
      {
        target: "sources-drop",
        title: "Or drop them in",
        body: "Drag files from your computer straight onto this window.",
      },
      {
        target: "sources-limit",
        title: "How full it is",
        body: "Each notebook holds a set number of sources.",
      },
    ],
  },
  "agent-settings": {
    label: "Agent settings tour",
    steps: [
      {
        target: "agent-avatar",
        title: "Give it a face",
        body: "Pick an emoji so you can spot this agent at a glance.",
      },
      {
        target: "agent-instructions",
        title: "How it works",
        body: "Tell it how to work and what to know about you, so it doesn't have to ask each time.",
      },
      {
        target: "agent-engine",
        title: "Which AI it runs on",
        body: "Choose the engine and the model behind it.",
      },
    ],
  },
} satisfies Record<string, { label: string; steps: readonly TourStep[] }>;
