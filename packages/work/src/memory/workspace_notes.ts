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

/** The agent's own line about the note, from the lines it keeps at the top. */
function noteDescription(content: string): string {
  const line = /^description:[ \t]*(.+?)[ \t]*$/m.exec(frontMatter.exec(content)?.[0] ?? "")?.[1];
  if (!line || /^[>|]/.test(line)) return "";
  const quoted = /^(["'])(.*)\1$/.exec(line);
  if (!quoted) return line;
  const value = quoted[2] ?? "";
  return quoted[1] === '"' ? value.replace(/\\(["\\])/g, "$1") : value.replace(/''/g, "'");
}

/**
 * What a note is about: the agent's own line, its first heading, or the file's name in words. The
 * project's files keep their names.
 */
export function noteTitle(note: Pick<WorkspaceNote, "path" | "content" | "saved">): string {
  if (!note.saved) return noteFile(note);
  const description = noteDescription(note.content);
  if (description) return description;
  const heading = /^#{1,3}\s+(.+?)\s*#*$/m.exec(noteText(note.content))?.[1];
  if (heading) return heading.replace(/[*_`]/g, "");
  const name = noteFile(note).replace(/\.md$/i, "").replace(/[-_]+/g, " ").trim();
  return name.charAt(0).toUpperCase() + name.slice(1);
}

/** The list of its notes the agent reads first, one line for each. */
export const noteIndex = (notes: readonly WorkspaceNote[]): WorkspaceNote | undefined =>
  notes.find((note) => note.saved && noteFile(note) === "MEMORY.md");

/** What the agent saved, newest first. Its index shows only while it is all there is. */
export function savedNotes(notes: readonly WorkspaceNote[]): WorkspaceNote[] {
  const index = noteIndex(notes);
  const saved = notes.filter((note) => note.saved && note !== index);
  if (!saved.length) return index ? [index] : [];
  return saved.sort((a, b) => (b.at ?? 0) - (a.at ?? 0));
}

/** The index without the line that leads to `file`. */
export const withoutNote = (index: string, file: string): string =>
  index
    .split("\n")
    .filter((line) => !line.includes(`](${file})`))
    .join("\n");
