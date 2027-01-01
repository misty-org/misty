/** What the app needs to read, write and export a Note nobody has open. Misty UI still calls a Note
 *  a page: here and in `noteEditor` its names become ours. */
export {
  canvasExtensions as exportExtensions,
  markdownToRows,
  newPage as newNote,
  pageDocSchema as noteDocSchema,
  pageFragment as noteFragment,
  pageFromState as noteFromState,
  pageJSON as noteJSON,
  pageToCanvas as noteToExport,
  resolveAsset,
  rowsText,
  startPage as startNote,
  type PageNames as NoteNames,
} from "@misty-ui/desktop/page/engine";
