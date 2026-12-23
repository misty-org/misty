import { Icon, Notice, OptionRow, SectionHeading } from "@misty/ui-native";
import { Folder, FolderPlus } from "lucide-react-native";
import { View } from "react-native";
import { useStore } from "@/model/store";

/** Picks the workspace something runs in, from every computer's. */
export function WorkspaceOptions({ picked, onPick, asleep, onAdd }: { picked?: string; onPick: (id: string) => void; /** What is said of a workspace whose computer sleeps. */ asleep: (computer: string) => string; onAdd?: () => void }) {
  const { workspaces, computers } = useStore();
  return (
    <View accessibilityRole="radiogroup" accessibilityLabel="Workspace">
      <SectionHeading title="Workspace" />
      {workspaces.length || onAdd ? null : <Notice message="Open a folder in Misty on your computer first." className="mx-3" />}
      {workspaces.map((item) => {
        const place = computers.find((each) => each.id === item.computerId);
        return (
          <OptionRow
            key={item.id}
            label={item.name}
            detail={place?.online ? place.name : asleep(place?.name ?? "its computer")}
            mark={<Icon icon={Folder} color="cream-muted" />}
            selected={item.id === picked}
            onPress={() => onPick(item.id)}
          />
        );
      })}
      {onAdd ? <OptionRow label="Add a workspace" mark={<Icon icon={FolderPlus} color="cream-muted" />} onPress={onAdd} /> : null}
    </View>
  );
}
