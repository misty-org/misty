import { IconButton, Markdown, Text } from "@misty-ui/mobile";
import { File } from "expo-file-system";
import { Pencil } from "lucide-react-native";
import { useEffect, useRef, useState } from "react";
import { Keyboard, ScrollView, View } from "react-native";
import type { Keeper } from "./edit/keeper";
import { TextEditor } from "./edit/TextEditor";
import { FileTools, useToolsRoom } from "./FileTools";

/** The most of a file that is shown. A longer one can still be shared to another app whole. */
const most = 200_000;

/** A text file as it is written, or Markdown with its headings and lists drawn. The pencil edits its text. */
export function TextViewer({
  uri,
  markdown,
  prose,
  keep,
  onProblem,
}: {
  uri: string;
  markdown: boolean;
  /** Words, not data. */ prose: boolean;
  keep?: Keeper;
  onProblem: (error: unknown) => void;
}) {
  const [words, setWords] = useState<string>();
  const [editing, setEditing] = useState(false);
  /** How the file marks its start and ends its lines, which editing leaves alone. */
  const own = useRef({ mark: "", windows: false });
  const room = useToolsRoom();
  useEffect(() => {
    let wanted = true;
    void new File(uri)
      .text()
      .then((text) => {
        if (!wanted) return;
        own.current = {
          mark: text.startsWith("\uFEFF") ? "\uFEFF" : "",
          windows: text.includes("\r\n"),
        };
        setWords(text.replace(/^\uFEFF/, "").replace(/\r\n/g, "\n"));
        // There is nothing to read in a new one.
        if (!text.trim()) setEditing(true);
      })
      .catch(() => wanted && onProblem(new Error("This file's text couldn't be read.")));
    return () => {
      wanted = false;
    };
    // It is read once for each address.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [uri]);
  if (words === undefined) return null;
  const cut = words.length > most;
  const text = cut ? words.slice(0, most) : words;
  if (editing && keep)
    return (
      <TextEditor
        text={words}
        markdown={markdown}
        prose={prose}
        onChange={(next) => {
          setWords(next);
          const { mark, windows } = own.current;
          keep.changed(async (to) => {
            const file = new File(to);
            await file.write(mark + (windows ? next.replace(/\n/g, "\r\n") : next));
            return file.size;
          });
        }}
        onDone={() => {
          Keyboard.dismiss();
          setEditing(false);
          void keep.flush();
        }}
      />
    );
  return (
    <View className="flex-1">
      <ScrollView
        className="flex-1"
        contentContainerStyle={{ paddingBottom: room }}
        contentContainerClassName="px-4 pt-4"
      >
        {markdown ? (
          <Markdown text={text} />
        ) : (
          <ScrollView horizontal showsHorizontalScrollIndicator={false}>
            <Text mono selectable size="meta">
              {text}
            </Text>
          </ScrollView>
        )}
        {cut ? (
          <Text size="meta" tone="muted" className="pt-4">
            The rest is too long to show here.
          </Text>
        ) : null}
      </ScrollView>
      {/* A part of a file must never be saved in place of all of it. */}
      {keep && !cut ? (
        <FileTools>
          <IconButton label="Edit" icon={Pencil} onPress={() => setEditing(true)} />
        </FileTools>
      ) : null}
    </View>
  );
}
