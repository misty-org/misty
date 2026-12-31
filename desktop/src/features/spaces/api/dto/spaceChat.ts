export type ChatComposerSuggestion =
  | { kind: "member"; id: string; label: string; detail: string }
  | { kind: "agent"; id: string; label: string; detail: string }
  | { kind: "role"; id: string; label: string; detail: string; color: string }
  | { kind: "channel"; id: string; label: string; detail: string; url: string }
  | {
      kind: "emoji";
      id: string;
      label: string;
      detail: string;
      emoji: string;
      imageUrl?: string;
      insertText?: string;
    }
  | {
      kind: "command";
      id: string;
      label: string;
      detail: string;
      botName?: string;
    };

export type ChatSuggestionTrigger = "@" | "#" | ":" | "/";
