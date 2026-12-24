import { Button, ConfirmSheet, EmptyState, GroupRow, Notice, PageHeader, RowGroup } from "@misty/ui-native";
import { replacedBy } from "@misty/work/files/file_versions";
import type { FileVersion } from "@misty/work/files/remote_tools";
import { useNavigation, useRoute, type RouteProp } from "@react-navigation/native";
import { useCallback, useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import type { Pages, PagesNavigation } from "@/shell/pages";
import { bytesText, dateText } from "./file_words";
import type { OpenPlace, PhoneFile } from "./source";
import { bringBackVersion, versionsOf } from "./tools/facts";
import { LookingState, useLooking } from "./use_looking";
import { WithPlace } from "./WithPlace";

/** The versions of a file that its computer kept whenever Misty replaced it. */
export function VersionsScreen() {
  const { placeId, file } = useRoute<RouteProp<Pages, "FilesVersions">>().params;
  return <WithPlace placeId={placeId} title="Versions">{(at) => <Versions at={at} file={file} />}</WithPlace>;
}

function Versions({ at, file }: { at: OpenPlace; file: PhoneFile }) {
  const navigation = useNavigation<PagesNavigation>();
  const { bottom } = useSafeAreaInsets();
  const { source, place } = at;
  const look = useCallback(() => versionsOf(source, file), [file, source]);
  const { answer, looking, problem, again } = useLooking(look);
  const [asked, setAsked] = useState<FileVersion>();
  const [asking, setAsking] = useState(false);
  const [back, setBack] = useState<string>();
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title="Versions" line={file.name} onBack={navigation.goBack} />
      {!answer ? (
        <LookingState title="Looking for versions" looking={looking} problem={problem} onAgain={again} />
      ) : !answer.length ? (
        <EmptyState title="No earlier versions" line={`${place.name} keeps one whenever Misty replaces this file there.`} />
      ) : (
        <ScrollView className="flex-1" contentContainerStyle={{ paddingTop: 13.5, paddingBottom: bottom + 18, gap: 13.5 }}>
          {back ? <Notice className="mx-3" message={back} /> : null}
          {problem ? <Notice className="mx-3" tone="error" message={problem.message} action={{ label: "Try again", onPress: again }} /> : null}
          <RowGroup note="When you restore one, what is there now is kept as a version too.">
            {answer.map((version) => (
              <GroupRow
                key={version.id}
                label={dateText(version.atMs)}
                line={`${replacedBy(version.who)}, ${bytesText(version.size)}`}
                end={
                  <Button
                    label="Restore"
                    accessibilityLabel={`Restore the version from ${dateText(version.atMs)}`}
                    onPress={() => {
                      setAsked(version);
                      setAsking(true);
                    }}
                  />
                }
              />
            ))}
          </RowGroup>
        </ScrollView>
      )}
      <ConfirmSheet
        open={asking}
        onClose={() => setAsking(false)}
        title={`Restore the version from ${dateText(asked?.atMs ?? 0)}?`}
        body={`It takes the place of “${file.name}” on ${place.name}. What is there now is kept as a version.`}
        confirm="Restore"
        onConfirm={async () => {
          if (!asked) return;
          await bringBackVersion(at, file, asked.id);
          setBack(`Restored the version from ${dateText(asked.atMs)}.`);
          again();
        }}
      />
    </View>
  );
}
