const names: Record<string, string> = {
  person: "You",
  agent: "An agent",
  files: "Files",
  sync: "Sync",
  saved: "A newer save",
};

/** Says who replaced an earlier version of a file. */
export const replacedBy = (who: string) => `${names[who] ?? "Someone"} replaced it`;
