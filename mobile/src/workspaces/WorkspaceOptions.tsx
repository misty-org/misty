import { Icon, Notice, OptionRow, SectionHeading } from "@misty-ui/mobile";
import { Folder, FolderPlus } from "lucide-react-native";
import { View } from "react-native";
import { useStore } from "@/model/store";
import { useWorkspaces } from "@/model/workspaceStore";

const emptyWorkspacesMessage = (name: string) =>
  `${name} has no workspaces yet. Open a folder in Misty there first.`;

/** Picks the workspace something runs in, from the open Space's on every computer or on one. */
export function WorkspaceOptions({
  picked,
  onPick,
  asleep,
  computerId,
  onAdd,
}: {
  picked?: string;
  computerId?: string;
  onPick: (id: string) => void;
  /** What is said of a workspace whose computer sleeps. */ asleep: (computer: string) => string;
  onAdd?: () => void;
}) {
  const computers = useStore((state) => state.computers);
  const all = useWorkspaces();
  const workspaces = computerId ? all.filter((item) => item.computerId === computerId) : all;
  const device = computers.find((each) => each.id === computerId);
  return (
    <View accessibilityRole="radiogroup" accessibilityLabel="Workspace">
      <SectionHeading title="Workspace" />
      {workspaces.length || onAdd ? null : (
        <Notice
          message={
            device
              ? emptyWorkspacesMessage(device.name)
              : "Open a folder in Misty on your computer first."
          }
          className="mx-3"
        />
      )}
      {workspaces.map((item) => {
        const place = computers.find((each) => each.id === item.computerId);
        return (
          <OptionRow
            key={item.id}
            label={item.name}
            detail={
              computerId
                ? undefined
                : place?.online
                  ? place.name
                  : asleep(place?.name ?? "its computer")
            }
            mark={<Icon icon={Folder} color="cream-muted" />}
            selected={item.id === picked}
            onPress={() => onPick(item.id)}
          />
        );
      })}
      {onAdd ? (
        <OptionRow
          label="Add a workspace"
          mark={<Icon icon={FolderPlus} color="cream-muted" />}
          onPress={onAdd}
        />
      ) : null}
    </View>
  );
}
