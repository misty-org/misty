import type { WorkspaceContents } from "@misty/core/files/workspaceFiles";
import { nameOf } from "@misty/core/files/workspaceFiles";
import { EmptyState, Spinner } from "@misty-ui/mobile";
import { useEffect, useState } from "react";
import { View } from "react-native";
import { dropFile, passingFile } from "@/features/library/contents";
import { FileContents } from "@/features/library/FileContents";
import { shownWith, sizeText, type Shown } from "@/features/library/kinds";

/** What can be in a file that isn't text. */
const binary = new Set<Shown>(["docs", "sheets", "slides", "pdf", "image", "video"]);

/** A file that isn't text, shown as the Library shows it. It is only read here. */
export function BinaryFile({
  path,
  contents,
  computer,
}: {
  path: string;
  contents: WorkspaceContents;
  computer: string;
}) {
  const name = nameOf(path);
  const shown = /\.(svg|ico|bmp|avif)$/i.test(name) ? "image" : shownWith(name);
  const [uri, setUri] = useState<string>();
  const [problem, setProblem] = useState<string>();
  const { data } = contents;
  const can = binary.has(shown);
  useEffect(() => {
    if (!data || !can) return;
    let wanted = true;
    const file = passingFile(name);
    file.write(data, { encoding: "base64" }).then(
      () => wanted && setUri(file.uri),
      (reason: unknown) =>
        wanted &&
        setProblem(reason instanceof Error ? reason.message : "This file couldn't be opened."),
    );
    return () => {
      wanted = false;
      dropFile(file.uri);
    };
  }, [can, data, name]);
  if (problem) return <EmptyState title={problem} />;
  if (!can) return <EmptyState title="Misty can’t show this kind of file" />;
  if (!data)
    return (
      <EmptyState
        title={`This file is ${sizeText(contents.size)}, too large to show here. Open it on ${computer}.`}
      />
    );
  if (!uri)
    return (
      <View className="flex-1 items-center justify-center">
        <Spinner label="Opening" size="leading" />
      </View>
    );
  return (
    <FileContents
      key={uri}
      name={name}
      shown={shown}
      contents={() => Promise.resolve(uri)}
      pictures={`${contents.changedAt}-${nameOf(uri)}`}
    />
  );
}
