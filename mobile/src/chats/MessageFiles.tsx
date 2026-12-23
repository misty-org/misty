import { FileKindMark, Press, Text } from "@misty/ui-native";
import { Image } from "expo-image";
import { View } from "react-native";
import { kindName, kindOf, sizeText, titleOf } from "@/library/kinds";
import type { Message, MessageFile } from "@/model/chat_types";
import { latest, useLibrary } from "@/model/library_store";

/** What went with a message: pictures as pictures, other files by name, and files of the Library it points to. */
export function MessageFiles({ message, onFile, onLibrary }: { message: Message; onFile: (file: MessageFile) => void; onLibrary: (id: string) => void }) {
  const { attachments = [], libraryIds = [] } = message;
  const library = useLibrary((state) => state.files);
  if (!attachments.length && !libraryIds.length) return null;
  const pictures = attachments.filter((file) => file.uri && file.mime.startsWith("image/"));
  const others = attachments.filter((file) => !pictures.includes(file));
  return (
    <View className="gap-1.5 pt-1.5 pb-0.5">
      {pictures.length ? (
        <View className="flex-row flex-wrap gap-1.5">
          {pictures.map((file) => (
            <Press key={file.id} scrolls accessibilityRole="imagebutton" accessibilityLabel={`${file.name}, picture`} wash="rounded-lg bg-row-active" className="overflow-hidden rounded-lg" onPress={() => onFile(file)}>
              <Image source={{ uri: file.uri }} contentFit="cover" style={pictures.length > 1 ? { width: 126, height: 126 } : { width: 234, height: 175 }} />
            </Press>
          ))}
        </View>
      ) : null}
      {others.map((file) => (
        <Chip key={file.id} name={file.name} line={file.size ? sizeText(file.size) : kindName(file.name)} onPress={() => onFile(file)} />
      ))}
      {libraryIds.map((id) => {
        const file = library.find((item) => item.id === id);
        return file ? (
          <Chip key={id} name={titleOf(file.name)} kindOfName={file.name} line={`In the library, ${sizeText(latest(file).size)}`} onPress={() => onLibrary(id)} />
        ) : (
          <Text key={id} size="meta" tone="muted">A library file that was deleted</Text>
        );
      })}
    </View>
  );
}

function Chip({ name, kindOfName = name, line, onPress }: { name: string; kindOfName?: string; line: string; onPress: () => void }) {
  return (
    <Press scrolls accessibilityLabel={`${name}, ${line}`} wash="rounded-lg bg-row-active" className="max-w-full flex-row items-center gap-2.5 self-start rounded-lg bg-row-hover px-3 py-2" onPress={onPress}>
      <FileKindMark bare kind={kindOf(kindOfName)} />
      <View className="min-w-0 shrink">
        <Text oneLine>{name}</Text>
        <Text oneLine size="caption" tone="muted">{line}</Text>
      </View>
    </Press>
  );
}
