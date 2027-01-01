import {
  afterSheet,
  ActionSheet,
  BottomSheet,
  Button,
  FileKindMark,
  Icon,
  Spinner,
  Text,
} from "@misty-ui/mobile";
import { Upload } from "lucide-react-native";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { useChats } from "@/state/chatStore";
import type { LibraryFile } from "@/state/libraryTypes";
import { titleOf } from "./kinds";
import { makeFile } from "./newFile";
import { uploadFiles } from "./upload";

const pages = [
  ["page", "Page"],
  ["docs", "Doc"],
  ["sheets", "Sheet"],
  ["slides", "Slides"],
  ["whiteboard", "Whiteboard"],
] as const;

/** Makes something new in the open Space's Library, or in one of its notebooks. */
export function NewFileSheet({
  open,
  notebook,
  onClose,
  onAdded,
}: {
  open: boolean;
  notebook?: LibraryFile;
  onClose: () => void;
  onAdded: (id: string) => void;
}) {
  const openSpace = useChats((state) => state.spaceId);
  const spaceId = notebook?.spaceId ?? openSpace;
  const { doing, problem, setProblem, run } = useDoing();
  // In a notebook it is seen by whoever sees that. Otherwise only by who made it.
  const place = notebook ? { notebookId: notebook.id } : undefined;

  const upload = async () => {
    const added = await uploadFiles(spaceId, place);
    if (added.length === 1) onAdded(added[0]!);
  };
  // The phone's own file picker, and what is said meanwhile, can't rise while this sheet is leaving.
  const start = (what: string, work: () => Promise<void>) => () =>
    afterSheet(() => run(what, work));
  const row = (kind: (typeof pages)[number][0] | "notebook", label: string) => ({
    label,
    face: <FileKindMark bare kind={kind} />,
    onPress: start(`Making the ${label.toLowerCase()}`, async () =>
      onAdded(await makeFile(spaceId, kind, place)),
    ),
  });
  return (
    <>
      <ActionSheet
        open={open}
        onClose={onClose}
        label={notebook ? `New in ${titleOf(notebook.name)}` : "New in the library"}
        rows={[
          ...(notebook ? [] : [row("notebook", "Notebook")]),
          ...pages.map(([kind, label]) => row(kind, label)),
          {
            label: "Upload files",
            face: <Icon icon={Upload} size="detail" color="cream-muted" />,
            onPress: start("", upload),
          },
        ]}
      />
      <BottomSheet
        open={Boolean(problem || doing)}
        onClose={() => setProblem(undefined)}
        title={problem ? "This couldn’t be added" : undefined}
        label="Adding to the library"
        footer={
          problem ? (
            <Button
              size="lg"
              variant="secondary"
              label="Close"
              onPress={() => setProblem(undefined)}
              className="mx-3 mt-3"
            />
          ) : undefined
        }
      >
        {problem ? (
          <Text tone="muted" className="px-4">
            {problem}
          </Text>
        ) : (
          <View className="items-center py-6">
            <Spinner label={doing} />
          </View>
        )}
      </BottomSheet>
    </>
  );
}
