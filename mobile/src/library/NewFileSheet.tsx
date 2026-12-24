import { afterSheet, ActionSheet, BottomSheet, Button, Spinner, Text } from "@misty/ui-native";
import { whiteboardText } from "@misty/work/files/whiteboard_file";
import { FileText, Frame, NotebookText, PenLine, Presentation, Table2, Upload } from "lucide-react-native";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { useChats } from "@/model/chat_store";
import { useLibrary } from "@/model/library_store";
import { OfficeFile, type OfficeKind } from "../../modules/office";
import { keptFile } from "./contents";
import { freeName, uploadFiles } from "./upload";

/** An empty canvas as its file holds it. */
const canvasText = `${JSON.stringify({ format: "misty-canvas", version: 1, state: "" }, null, 2)}\n`;

/** Adds to the open Space's Library. */
export function NewFileSheet({ open, onClose, onAdded }: { open: boolean; onClose: () => void; onAdded: (id: string) => void }) {
  const spaceId = useChats((state) => state.spaceId);
  const add = useLibrary((state) => state.add);
  const { doing, problem, setProblem, run } = useDoing();

  const makeOffice = async (kind: OfficeKind, title: string, format: string) => {
    const name = freeName(spaceId, title, `.${format}`);
    const made = await OfficeFile.open(kind);
    const to = keptFile(name);
    const { size } = await made.save(format, to.uri).finally(() => made.close());
    onAdded(await add(spaceId, name, to.uri, size));
  };
  const makeText = async (title: string, extension: string, text: string) => {
    const name = freeName(spaceId, title, extension);
    const to = keptFile(name);
    to.writeSync(text);
    onAdded(await add(spaceId, name, to.uri, to.size));
  };
  const upload = async () => {
    const added = await uploadFiles(spaceId);
    if (added.length === 1) onAdded(added[0]!);
  };
  // The phone's own file picker, and what is said meanwhile, can't rise while this sheet is leaving.
  const start = (what: string, work: () => Promise<void>) => () => afterSheet(() => run(what, work));
  return (
    <>
      <ActionSheet
        open={open}
        onClose={onClose}
        label="Add to the library"
        rows={[
          { label: "New document", icon: FileText, onPress: start("Making the document", () => makeOffice("docs", "Untitled document", "docx")) },
          { label: "New sheet", icon: Table2, onPress: start("Making the sheet", () => makeOffice("sheets", "Untitled sheet", "xlsx")) },
          { label: "New presentation", icon: Presentation, onPress: start("Making the presentation", () => makeOffice("slides", "Untitled presentation", "pptx")) },
          { label: "New note", icon: NotebookText, onPress: start("Making the note", () => makeText("Untitled note", ".md", "\n")) },
          { label: "New canvas", icon: Frame, onPress: start("Making the canvas", () => makeText("Untitled canvas", ".canvas", canvasText)) },
          { label: "New whiteboard", icon: PenLine, onPress: start("Making the whiteboard", () => makeText("Untitled whiteboard", ".excalidraw", whiteboardText())) },
          { label: "Upload files", icon: Upload, onPress: start("", upload) },
        ]}
      />
      <BottomSheet
        open={Boolean(problem || doing)}
        onClose={() => setProblem(undefined)}
        title={problem ? "This couldn’t be added" : undefined}
        label="Adding to the library"
        footer={problem ? <Button size="lg" variant="secondary" label="Close" onPress={() => setProblem(undefined)} className="mx-3 mt-3" /> : undefined}
      >
        {problem ? (
          <Text tone="muted" className="px-4">{problem}</Text>
        ) : (
          <View className="items-center py-6"><Spinner label={doing} /></View>
        )}
      </BottomSheet>
    </>
  );
}
