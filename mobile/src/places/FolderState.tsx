import { EmptyState, Notice, Spinner } from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import { Linking, View } from "react-native";
import type { PagesNavigation } from "@/shell/pages";
import type { usePhonePlaces } from "./phone";
import type { FilePlace, FilesProblem } from "./source";
import { onAndroid, phoneSettings, phoneSystem, phoneWord } from "@/shell/this_phone";

/** "Remote control is off. Turn it on." as a title and what to do about it. */
function parts(message: string) {
  const cut = /[.!?] (?=\p{Lu})/u.exec(message);
  const title = cut ? message.slice(0, cut.index) : message.replace(/\.$/, "");
  return { title, line: cut ? message.slice(cut.index + 2) : undefined };
}

/** Why a folder can't be shown, with the one thing to do about it. `checks` when its page asks a waiting computer again by itself. */
export function FolderProblem({ problem, checks, onAgain }: { problem: FilesProblem; checks?: boolean; onAgain: () => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const action =
    problem.code === "two_factor_required"
      ? { label: "Open Settings", onPress: () => navigation.navigate("Settings") }
      : problem.code === "signed_out"
        ? { label: "Open Settings", onPress: () => navigation.navigate("StorageAccounts") }
      : { label: problem.code === "device_waiting" ? "Check again" : "Try again", onPress: onAgain };
  const { title, line } = parts(problem.message);
  return <EmptyState title={title} line={line ?? (checks && problem.code === "device_waiting" ? "This page opens by itself after that." : undefined)} action={action} />;
}

export function FolderReading({ name }: { name: string }) {
  return (
    <View className="flex-1 items-center justify-center p-6">
      <Spinner label={`Opening ${name}`} size="leading" />
    </View>
  );
}

type Photos = ReturnType<typeof usePhonePlaces>["photos"];

/** What stands in place of the pictures until Misty may see any. */
export function photosClosed(place: FilePlace, photos: Photos, onAsk: () => void, trouble?: string) {
  if (place.kind !== "photos") return undefined;
  if (photos === "unasked")
    return (
      <EmptyState
        title="See your photos here"
        line={trouble ?? `${phoneSystem} asks which ones Misty can see. They stay on this ${phoneWord} until you copy them somewhere.`}
        action={{ label: "Choose photos", onPress: onAsk }}
      />
    );
  if (photos === "denied")
    return (
      <EmptyState
        title="Misty can't see your photos"
        line={`You can allow it in ${phoneSettings}, under ${onAndroid ? "Permissions" : "Photos"}.`}
        action={{ label: onAndroid ? "Open settings" : `Open ${phoneSettings}`, onPress: () => void Linking.openSettings() }}
      />
    );
  return undefined;
}

export function SomePhotos({ place, photos, onChoose }: { place: FilePlace; photos: Photos; onChoose: () => void }) {
  if (place.kind !== "photos" || photos !== "some") return null;
  return <Notice className="mx-3 mt-2" message="Only the photos you chose are here." action={{ label: "Choose more", onPress: onChoose }} />;
}
