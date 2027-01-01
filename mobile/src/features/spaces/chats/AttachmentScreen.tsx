import { FileKindMark, IconButton, PageHeader, PaneLoading } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Share } from "lucide-react-native";
import { View } from "react-native";
import { VersionContents } from "@/features/library/FileScreen";
import { shareFile } from "@/features/library/FileSheets";
import { kindOf, sizeText, titleOf } from "@/features/library/kinds";
import type { LibraryFile } from "@/state/libraryTypes";
import { useSpaceFile } from "@/state/spaceFiles";
import type { Pages } from "@/app/shell/pages";

/** A file that went with a message or a task. It is only read here. */
export function AttachmentScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "Attachment">) {
  const { id, spaceId, name, size } = route.params;
  const { uri, problem, retry } = useSpaceFile(spaceId, { id, name });
  // The Library's viewers want a file with versions, and this one has only itself.
  const version = { version: 1, size, savedBy: "", at: 0, source: uri };
  const file: LibraryFile = { id, spaceId, name, createdBy: "", versions: [version] };
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title={titleOf(name)}
        line={size ? sizeText(size) : undefined}
        leading={<FileKindMark bare kind={kindOf(name)} />}
        onBack={navigation.goBack}
        actions={
          uri ? (
            <IconButton label="Share a copy" icon={Share} onPress={() => void shareFile(file)} />
          ) : undefined
        }
      />
      {uri ? (
        <VersionContents file={file} version={version} />
      ) : (
        <PaneLoading label={`Opening ${name}`} problem={problem} onRetry={retry} />
      )}
    </View>
  );
}
