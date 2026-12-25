import { ActionSheet, afterSheet, Icon, NavRow, Notice, SectionHeading, Text } from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import { CloudUpload, Eye, Folder, FolderPlus, PinOff, Star } from "lucide-react-native";
import { Fragment, useEffect, useState } from "react";
import { useOpened } from "@/shell/opened";
import type { PagesNavigation } from "@/shell/pages";
import { hasEngine } from "../../modules/session";
import { CopyRows } from "./CopyRows";
import { PlaceIcon } from "./FileItem";
import { useFilePlaces } from "./file_places";
import { pinWord } from "./FileSheets";
import type { Step } from "./file_words";
import { unpin, usePins } from "./pins";
import { wasStopped, type FilePlace } from "./source";
import { findUnsaved } from "./unsaved";
import { asProblem } from "./use_folder";

/** The computers and folders Files opens, as rows in Work, with the folders that are pinned on each. With a computer picked, only that one. */
export function FoldersGroup({ computerId }: { computerId?: string }) {
  const navigation = useNavigation<PagesNavigation>();
  const opened = useOpened();
  const { places, sourceOf, addFolder } = useFilePlaces();
  const pins = usePins((state) => state.pins);
  useEffect(() => void findUnsaved(places, sourceOf), [places, sourceOf]);
  const [problem, setProblem] = useState<string>();
  const [held, setHeld] = useState<{ place: FilePlace; pin: Step }>();
  const [holding, setHolding] = useState(false);
  const add = async () => {
    setProblem(undefined);
    await addFolder?.().catch((error: unknown) => !wasStopped(error) && setProblem(asProblem(error).message));
  };
  const open = (place: FilePlace, pin?: Step) => navigation.navigate("Place", { placeId: place.id, trail: pin && [pin] });
  const shown = places.filter((place) => !computerId || place.computerId === computerId);
  return (
    <>
      <SectionHeading title="Folders" />
      {computerId ? null : <NavRow mark={<Icon icon={Star} color="cream-muted" />} label="Recent, starred and more" active={opened.is("FilesOverview")} onPress={() => navigation.navigate("FilesOverview")} />}
      {shown.map((place) => (
        <Fragment key={place.id}>
          <NavRow mark={<PlaceIcon place={place} />} label={place.name} active={opened.is("Place", { placeId: place.id, trail: undefined })} onPress={() => open(place)} />
          {pins[place.id]?.map((pin) => (
            <NavRow
              key={pin.path}
              mark={<Icon icon={Folder} color="cream-muted" />}
              label={pin.name}
              hint={`on ${place.name}`}
              end={<Text size="caption" tone="muted" oneLine className="max-w-1/2">{place.name}</Text>}
              onPress={() => open(place, pin)}
              onLongPress={() => {
                setHeld({ place, pin });
                setHolding(true);
              }}
            />
          ))}
        </Fragment>
      ))}
      {computerId || !addFolder ? null : <NavRow mark={<Icon icon={FolderPlus} color="cream-muted" />} label="Add folder" onPress={() => void add()} />}
      {computerId || !hasEngine ? null : <NavRow mark={<Icon icon={CloudUpload} color="cream-muted" />} label="Add cloud or NAS" active={opened.is("StorageAccounts")} onPress={() => navigation.navigate("StorageAccounts")} />}
      {problem ? <Notice className="mx-3 mt-1" tone="error" message={problem} /> : null}
      <CopyRows />
      {held ? (
        <ActionSheet
          open={holding}
          onClose={() => setHolding(false)}
          label={held.pin.name}
          rows={[
            { label: "Open", icon: Eye, onPress: () => afterSheet(() => open(held.place, held.pin)) },
            { label: pinWord(true), icon: PinOff, onPress: () => unpin(held.place.id, held.pin.path) },
          ]}
        />
      ) : null}
    </>
  );
}
