import { afterSheet, ActionSheet } from "@misty/ui-native";
import { File } from "expo-file-system";
import { FileText, Frame, NotebookText, PenLine, Presentation, Table2, Upload } from "lucide-react-native";
import { useChats } from "@/model/chat_store";
import { useLibrary } from "@/model/library_store";
import { OfficeFile, type OfficeKind } from "../../modules/office";
import { keptFile } from "./contents";

const emptyBoard = `${JSON.stringify({ type: "excalidraw", version: 2, source: "misty", elements: [], appState: {}, files: {} })}\n`;

/** Adds to the open Space's Library. */
export function NewFileSheet({ open, onClose, onAdded }: { open: boolean; onClose: () => void; onAdded: (id: string) => void }) {
  const spaceId = useChats((state) => state.spaceId);
  const { files, add } = useLibrary();

  /** "Untitled sheet", then "Untitled sheet 2". */
  const freeName = (name: string, extension: string) => {
    const taken = new Set(files.filter((file) => file.spaceId === spaceId).map((file) => file.name));
    let free = `${name}${extension}`;
    for (let count = 2; taken.has(free); count++) free = `${name} ${count}${extension}`;
    return free;
  };
  const makeOffice = async (kind: OfficeKind, title: string, format: string) => {
    const name = freeName(title, `.${format}`);
    const made = await OfficeFile.open(kind);
    const to = keptFile(name);
    const { size } = await made.save(format, to.uri);
    await made.close();
    onAdded(add(spaceId, name, to.uri, size));
  };
  const makeText = (title: string, extension: string, text = "") => {
    const name = freeName(title, extension);
    const to = keptFile(name);
    to.writeSync(text);
    onAdded(add(spaceId, name, to.uri, to.size));
  };
  const upload = async () => {
    const picked = await File.pickFileAsync();
    if (picked.canceled) return;
    const from = picked.result;
    const to = keptFile(from.name);
    await from.copy(to);
    const [, name = from.name, extension = ""] = /^(.*?)(\.[^.]+)?$/.exec(from.name) ?? [];
    onAdded(add(spaceId, freeName(name, extension), to.uri, to.size));
  };
  return (
    <ActionSheet
      open={open}
      onClose={onClose}
      label="Add to the library"
      rows={[
        { label: "New doc", icon: FileText, onPress: () => void makeOffice("docs", "Untitled doc", "docx") },
        { label: "New sheet", icon: Table2, onPress: () => void makeOffice("sheets", "Untitled sheet", "xlsx") },
        { label: "New slides", icon: Presentation, onPress: () => void makeOffice("slides", "Untitled slides", "pptx") },
        { label: "New note", icon: NotebookText, onPress: () => makeText("Untitled note", ".md") },
        { label: "New canvas", icon: Frame, onPress: () => makeText("Untitled canvas", ".canvas") },
        { label: "New whiteboard", icon: PenLine, onPress: () => makeText("Untitled whiteboard", ".excalidraw", emptyBoard) },
        // The phone's own file picker can't rise while this sheet is leaving.
        { label: "Upload a file", icon: Upload, onPress: () => afterSheet(upload) },
      ]}
    />
  );
}
