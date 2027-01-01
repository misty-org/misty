import { afterSheet, ComposerFiles } from "@misty-ui/mobile";
import { Image } from "expo-image";
import { FileText, ImagePlus } from "lucide-react-native";
import { useState } from "react";
import { kindName, kindOf, sizeText } from "@/features/library/kinds";
import {
  pickFiles,
  pickPhotos,
  useDraftFiles,
  type DraftFile,
  type SpacePlace,
} from "@/state/draftFiles";

const noFiles: DraftFile[] = [];
export const useFilesOf = (draft: string) =>
  useDraftFiles((state) => state.byDraft[draft]) ?? noFiles;

/** The files that go with a message still being written. */
export function DraftFiles({ draft }: { draft: string }) {
  const files = useFilesOf(draft);
  const { remove, retry } = useDraftFiles.getState();
  return (
    <ComposerFiles
      files={files.map(({ uri, mime, size, sent: _, space: _space, to: _to, ...file }) => ({
        ...file,
        kind: kindOf(file.name),
        details: size ? sizeText(size) : kindName(file.name),
        picture:
          uri && mime.startsWith("image/") ? (
            <Image source={{ uri }} contentFit="cover" style={{ width: "100%", height: "100%" }} />
          ) : undefined,
      }))}
      onRemove={(id) => remove(draft, id)}
      onRetry={(id) => retry(draft, id)}
    />
  );
}

/** Rows of an "Add" sheet that pick photos and files for a message, and why the last pick failed. */
export function useFilePicks(draft: string, most?: number, to?: SpacePlace) {
  const [problem, setProblem] = useState<string>();
  const choose = (pick: typeof pickFiles) =>
    afterSheet(() => {
      setProblem(undefined);
      pick().then(
        (picked) => {
          const { byDraft, add } = useDraftFiles.getState();
          const room =
            most === undefined ? picked.length : Math.max(0, most - (byDraft[draft]?.length ?? 0));
          if (picked.length > room) setProblem(`A message can have up to ${most} files.`);
          if (picked.length && room) add(draft, picked.slice(0, room), to);
        },
        (reason: Error) => setProblem(reason.message),
      );
    });
  return {
    problem,
    rows: [
      { label: "Photos", icon: ImagePlus, onPress: () => choose(pickPhotos) },
      { label: "Files", icon: FileText, onPress: () => choose(pickFiles) },
    ],
  };
}
