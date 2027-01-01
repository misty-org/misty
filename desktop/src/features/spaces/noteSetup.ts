// What each app connects to notes at startup. Nothing here loads the note editor itself.
export { loadNoteRoutes, noteExportPort, noteNativeRoutesPort } from "./note/noteApi";
export type { NoteExportFormat } from "./note/noteExport";
