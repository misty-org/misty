import { afterSheet, Button, ButtonPair, ChatRow, ChoiceRow, ConfirmSheet, EmptyState, FileKindMark, Notice, PageHeader, PropertyChip, RowGroup, SectionHeading, Text } from "@misty/ui-native";
import type { Arrangement, MergePolicy, OrganizeBy, Period } from "@misty/work/files/remote_tools";
import { useNavigation, useRoute, type RouteProp } from "@react-navigation/native";
import { useCallback, useState } from "react";
import { FlatList, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import type { Pages, PagesNavigation } from "@/shell/pages";
import { isComputer } from "./computer_source";
import { countText, markOf, type Step } from "./file_words";
import type { OpenPlace, PhoneFile } from "./source";
import { planArrange } from "./tools/arrange";
import { LookingState, useLooking } from "./use_looking";
import { WithPlace } from "./WithPlace";

/** Sorts a folder out: into folders, into one folder, or into another one. Everything it would do is shown first. */
export function ArrangeScreen() {
  const { placeId, folder, into } = useRoute<RouteProp<Pages, "FilesArrange">>().params;
  return <WithPlace placeId={placeId} title="Sort into folders">{(at) => <Arrange at={at} folder={folder} into={into} />}</WithPlace>;
}

const ways: { value: OrganizeBy | "flatten"; label: string; line: string }[] = [
  { value: "kind", label: "By kind", line: "Pictures, Videos, Documents and so on" },
  { value: "extension", label: "By extension", line: "JPG, PDF and so on" },
  { value: "taken", label: "By date taken", line: "When a picture was taken, or else when it changed" },
  { value: "modified", label: "By date changed", line: "A folder for each year, month or day" },
  { value: "flatten", label: "Take everything out of its folders", line: "All files come up into this folder, and the empty folders go" },
];
const periods: { value: Period; label: string }[] = [
  { value: "year", label: "Year" },
  { value: "month", label: "Month" },
  { value: "day", label: "Day" },
];
const policies: { value: MergePolicy; label: string; line: string }[] = [
  { value: "keep-newer", label: "Keep the newer", line: "The older of two with one name goes" },
  { value: "keep-both", label: "Keep both", line: "The one that comes gets a number" },
  { value: "replace", label: "Replace", line: "The one that comes takes its place" },
  { value: "skip", label: "Skip", line: "The one that comes stays where it is" },
];

const lastOf = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;

function Arrange({ at: { place, source }, folder, into }: { at: OpenPlace; folder: PhoneFile; into?: Step }) {
  const navigation = useNavigation<PagesNavigation>();
  const { bottom } = useSafeAreaInsets();
  const [way, setWay] = useState<OrganizeBy | "flatten">("kind");
  const [period, setPeriod] = useState<Period>("month");
  const [policy, setPolicy] = useState<MergePolicy>("keep-newer");
  const { path, name } = folder;
  const to = into?.path;
  const key = [to, way, period, policy].join(" ");
  const look = useCallback(
    (signal: AbortSignal) => {
      const arrangement: Arrangement =
        to !== undefined ? { how: "merge", path, into: to, policy } : way === "flatten" ? { how: "flatten", dir: path } : { how: "organize", dir: path, by: way, period };
      return planArrange({ place, source }, arrangement, name, signal).then((plan) => ({ key, plan }));
    },
    [key, name, path, period, place, policy, source, to, way],
  );
  const { answer, looking, problem, again } = useLooking(look);
  // What is shown is still the plan of the choice before until the new one is here.
  const plan = looking || problem || answer?.key !== key ? undefined : answer.plan;
  // Only a computer can read when a picture was taken.
  const offered = isComputer(source) ? ways : ways.filter(({ value }) => value !== "taken");
  const forever = !source.keepsReplaced && source.removes !== "trash";
  const replaces = into !== undefined && (policy === "replace" || policy === "keep-newer");
  const [asking, setAsking] = useState(false);
  const go = () => {
    plan?.go();
    navigation.goBack();
  };
  const header = (
    <View className="gap-3 pt-3 pb-1">
      {into ? (
        <>
          <Text tone="muted" className="px-4">{`Everything in “${name}” goes into “${into.name}”. When both have a file with the same name:`}</Text>
          <RowGroup note={replaces ? `What is replaced ${forever ? "is deleted for good" : "goes to the Trash"}.` : undefined}>
            {policies.map(({ value, label, line }) => (
              <ChoiceRow key={value} label={label} line={line} selected={policy === value} onPress={() => setPolicy(value)} />
            ))}
          </RowGroup>
        </>
      ) : (
        <RowGroup>
          {offered.map(({ value, label, line }) => (
            <ChoiceRow key={value} label={label} line={line} selected={way === value} onPress={() => setWay(value)} />
          ))}
        </RowGroup>
      )}
      {!into && (way === "taken" || way === "modified") ? (
        <View className="flex-row flex-wrap gap-1.5 px-4">
          {periods.map(({ value, label }) => (
            <PropertyChip key={value} label="A folder for each" value={label} selected={period === value} onPress={() => setPeriod(value)} />
          ))}
        </View>
      ) : null}
      {plan?.count ? <SectionHeading title={`${countText(plan.count, "file")} to move`} /> : null}
      {plan?.skipped ? <Notice className="mx-3" message={`${countText(plan.skipped)} ${plan.skipped === 1 ? "stays" : "stay"} where ${plan.skipped === 1 ? "it is" : "they are"}.`} /> : null}
    </View>
  );
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title={into ? "Merge folders" : "Sort into folders"} line={name} onBack={navigation.goBack} />
      <FlatList
        data={plan?.moves ?? []}
        keyExtractor={({ from }) => from}
        className="flex-1"
        contentContainerStyle={{ flexGrow: 1, paddingBottom: 18 }}
        ListHeaderComponent={header}
        ListEmptyComponent={
          plan ? (
            <EmptyState title="Nothing to move" line="Everything is already in place." />
          ) : (
            <LookingState title="Working out what goes where" looking={looking} problem={problem} onAgain={again} />
          )
        }
        ListFooterComponent={
          plan && plan.count > plan.moves.length ? <Text size="meta" tone="muted" className="px-4 py-2">{`And ${countText(plan.count - plan.moves.length, "file")} more.`}</Text> : undefined
        }
        renderItem={({ item }) => (
          <ChatRow
            face={<FileKindMark kind={markOf({ path: item.from, name: item.name, folder: false, size: 0, modifiedAt: 0 })} />}
            name={item.name}
            line={`${item.replace ? "Replaces the one in" : "Into"} ${item.to === path ? name : lastOf(item.to) || place.name}`}
          />
        )}
      />
      <View style={{ paddingBottom: Math.max(bottom, 9) }} className="border-t-[0.5px] border-charcoal-border px-3 pt-2">
        <ButtonPair>
          <Button size="lg" variant="quiet" label="Cancel" onPress={navigation.goBack} />
          <Button
            size="lg"
            variant="primary"
            label={plan?.count ? `Move ${countText(plan.count, "file")}` : "Move"}
            disabled={!plan?.count}
            onPress={() => (replaces && forever ? setAsking(true) : go())}
          />
        </ButtonPair>
      </View>
      <ConfirmSheet
        open={asking}
        onClose={() => setAsking(false)}
        title={`Merge “${name}” into “${into?.name ?? ""}”?`}
        body="What is replaced is deleted for good. You can't undo this."
        confirm="Merge"
        danger
        onConfirm={() => afterSheet(go)}
      />
    </View>
  );
}
