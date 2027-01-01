import { FileKindMark, Press, Spinner, Text } from "@misty-ui/mobile";
import { Image } from "expo-image";
import { View } from "react-native";
import { kindName, kindOf, sizeText, titleOf } from "@/features/library/kinds";
import type { Message, MessageFile } from "@/state/chatTypes";
import { useSpaceFile } from "@/state/spaceFiles";

type Held = { onPress: () => void; onLongPress?: () => void };

/** What went with a message: pictures as pictures, other files by name, and files of the Library it points to. */
export function MessageFiles({
  message,
  onFile,
  onLibrary,
  onHold,
}: {
  message: Message;
  onFile: (message: Message, file: MessageFile) => void;
  onLibrary: (id: string) => void;
  /** Holding one of them holds the message. */
  onHold?: () => void;
}) {
  const { attachments, library } = message;
  if (!attachments.length && !library.length) return null;
  const pictures = attachments.filter((file) => file.mime.startsWith("image/"));
  const others = attachments.filter((file) => !pictures.includes(file));
  return (
    <View className="gap-1.5 pt-1.5 pb-0.5">
      {pictures.length ? (
        <View className="flex-row flex-wrap gap-1.5">
          {pictures.map((file) => (
            <Picture
              key={file.id}
              spaceId={message.spaceId}
              file={file}
              small={pictures.length > 1}
              onPress={() => onFile(message, file)}
              onLongPress={onHold}
            />
          ))}
        </View>
      ) : null}
      {others.map((file) => (
        <Chip
          key={file.id}
          name={file.name}
          line={file.size ? sizeText(file.size) : kindName(file.name)}
          onPress={() => onFile(message, file)}
          onLongPress={onHold}
        />
      ))}
      {library.map((file) =>
        file.name ? (
          <Chip
            key={file.id}
            name={titleOf(file.name)}
            kindOfName={file.name}
            line={`In the library, ${sizeText(file.size)}`}
            onPress={() => onLibrary(file.id)}
            onLongPress={onHold}
          />
        ) : (
          <Text key={file.id} size="meta" tone="muted">
            A library file that was deleted
          </Text>
        ),
      )}
    </View>
  );
}

/** A picture is fetched as its message is drawn. If it can't be had, it is offered by name like any file. */
function Picture({
  spaceId,
  file,
  small,
  ...held
}: { spaceId: string; file: MessageFile; small: boolean } & Held) {
  const { uri, problem } = useSpaceFile(spaceId, file);
  if (problem) return <Chip name={file.name} line={problem} {...held} />;
  const size = small ? { width: 126, height: 126 } : { width: 234, height: 175 };
  return (
    <Press
      scrolls
      accessibilityRole="imagebutton"
      accessibilityLabel={`${file.name}, picture`}
      wash="rounded-lg bg-row-active"
      className="items-center justify-center overflow-hidden rounded-lg bg-row-hover"
      style={size}
      {...held}
    >
      {uri ? <Image source={{ uri }} contentFit="cover" style={size} /> : <Spinner />}
    </Press>
  );
}

function Chip({
  name,
  kindOfName = name,
  line,
  ...held
}: { name: string; kindOfName?: string; line: string } & Held) {
  return (
    <Press
      scrolls
      accessibilityLabel={`${name}, ${line}`}
      wash="rounded-lg bg-row-active"
      className="max-w-full flex-row items-center gap-2.5 self-start rounded-lg bg-row-hover px-3 py-2"
      {...held}
    >
      <FileKindMark bare kind={kindOf(kindOfName)} />
      <View className="min-w-0 shrink">
        <Text oneLine>{name}</Text>
        <Text oneLine size="caption" tone="muted">
          {line}
        </Text>
      </View>
    </Press>
  );
}
