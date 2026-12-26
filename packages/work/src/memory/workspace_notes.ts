/** A Markdown file an agent reads in one workspace: a note of its own, or the project's instructions. */
export interface WorkspaceNote {
  id: string;
  path: string;
  content: string;
  /** Written by the agent. Anything else belongs to the project. */
  saved: boolean;
  /** The agent's own file, which the person can change. */
  editable: boolean;
  /** When it was last written, in milliseconds. */
  at: number | null;
  /** The agent wrote a note of the same name in another workspace too. */
  elsewhere: boolean;
}

export interface WorkspaceNotes {
  notes: WorkspaceNote[];
  errors: string[];
}

const frontMatter = /^---\r?\n[\s\S]*?\r?\n---\r?\n+/;

/** What a person reads: the note without the lines the agent keeps for itself at its top. */
export const noteText = (content: string): string => content.replace(frontMatter, "");

/** Puts a changed text back under the lines the agent keeps at the top. */
export const withNoteText = (content: string, text: string): string =>
  `${frontMatter.exec(content)?.[0] ?? ""}${text}`;

export const noteFile = (note: Pick<WorkspaceNote, "path">): string =>
  note.path.split(/[\\/]/).pop() ?? note.path;

/** The first heading, or the file's name in words. The project's files keep their names. */
export function noteTitle(note: Pick<WorkspaceNote, "path" | "content" | "saved">): string {
  if (!note.saved) return noteFile(note);
  const heading = /^#{1,3}\s+(.+?)\s*#*$/m.exec(noteText(note.content))?.[1];
  if (heading) return heading.replace(/[*_`]/g, "");
  const name = noteFile(note)
    .replace(/\.md$/i, "")
    .replace(/[-_]+/g, " ")
    .trim();
  return name.charAt(0).toUpperCase() + name.slice(1);
}

/** Where a note is kept once it outlives its workspace. */
export function keptNotePath(note: Pick<WorkspaceNote, "path" | "content" | "saved">): string {
  const slug = noteTitle(note)
    .toLowerCase()
    .normalize("NFKD")
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "")
    .slice(0, 60)
    .replace(/-$/, "");
  return `how-tos/${slug || "how-to"}.md`;
}
