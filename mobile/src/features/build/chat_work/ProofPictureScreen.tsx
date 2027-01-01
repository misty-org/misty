import { IconButton, Notice, PageHeader, PaneLoading } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Share } from "lucide-react-native";
import { View } from "react-native";
import { VersionContents } from "@/features/library/FileScreen";
import { shareFile } from "@/features/library/FileSheets";
import type { LibraryFile } from "@/state/libraryTypes";
import { useLoaded } from "@/state/loaded";
import { useStore } from "@/state/store";
import type { Pages } from "@/app/shell/pages";
import { fetchProofFile, proofFileName } from "./proofFiles";
import { STALE } from "./proofWords";

/** A picture or a recording of a chat's work. */
export function ProofPictureScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "ProofPicture">) {
  const { conversationId, picture } = route.params;
  const deviceId = useStore(
    (state) => state.conversations.find((item) => item.id === conversationId)?.device_id,
  );
  const computer = useStore((state) => state.computers.find((item) => item.id === deviceId));
  const {
    answer: uri,
    problem,
    reload,
  } = useLoaded(deviceId ? `${deviceId} ${picture.id}` : "", () =>
    fetchProofFile(conversationId, picture, deviceId ?? ""),
  );
  const title = picture.label || (picture.kind === "video" ? "Recording" : "Picture");
  const why = !deviceId
    ? "Its computer was removed."
    : problem && computer && !computer.online
      ? `${computer.name} is asleep or offline. This is read from it, so it has to be awake.`
      : problem;
  // The Library's viewers want a file with versions, and this one has only itself.
  const version = { version: 1, size: picture.bytes, savedBy: "", at: 0, source: uri ?? "" };
  const file: LibraryFile = {
    id: `proof-${picture.id}`,
    spaceId: "",
    name: proofFileName(picture),
    createdBy: "",
    versions: [version],
  };
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title={title}
        onBack={navigation.goBack}
        actions={
          uri ? (
            <IconButton label="Share a copy" icon={Share} onPress={() => void shareFile(file)} />
          ) : undefined
        }
      />
      {picture.stale ? <Notice message={`${STALE} this was taken.`} className="mx-3 mb-2" /> : null}
      {uri ? (
        <VersionContents file={file} version={version} />
      ) : (
        <PaneLoading label={`Opening ${title}`} problem={why} onRetry={reload} />
      )}
    </View>
  );
}
