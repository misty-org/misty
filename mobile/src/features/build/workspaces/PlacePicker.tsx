import type { PlaceFolder } from "@misty/core/workspaces/workspaceRequests";
import { EmptyState, Icon, OptionRow, PaneLoading, Text } from "@misty-ui/mobile";
import { CornerLeftUp, Folder, FolderGit2 } from "lucide-react-native";
import { View } from "react-native";
import { useAsked } from "@/state/asked";
import type { Computer } from "@/state/types";

/** The folders gone through from a linked one, the open one last. */
export type Trail = readonly PlaceFolder[];
export const placeOf = (trail: Trail) => {
  const last = trail.at(-1);
  return last && { root: last.root, path: last.path };
};
export const trailText = (trail: Trail) => trail.map((item) => item.name).join(" / ");

/** Goes through a computer's folders, starting from the ones its owner linked. The open folder is the picked one. */
export function PlacePicker({
  computer,
  trail,
  onChange,
}: {
  computer: Computer;
  trail: Trail;
  onChange: (trail: Trail) => void;
}) {
  const place = placeOf(trail);
  const { answer, problem, reload } = useAsked(
    computer.online ? computer.id : undefined,
    "workspaces.folders",
    place ? { place } : {},
  );
  if (!computer.online)
    return (
      <Text
        tone="muted"
        className="px-4"
      >{`${computer.name} is asleep or offline. Its folders are read from it, so it has to be awake.`}</Text>
    );
  return (
    <View>
      {trail.length ? (
        <OptionRow
          label={trailText(trail)}
          detail="Go up"
          mark={<Icon icon={CornerLeftUp} color="cream-muted" />}
          onPress={() => onChange(trail.slice(0, -1))}
        />
      ) : null}
      {answer ? (
        answer.folders.length ? (
          answer.folders.map((folder) => (
            <OptionRow
              key={`${folder.root}/${folder.path}`}
              label={folder.name}
              detail={folder.repository ? "Repository" : undefined}
              mark={<Icon icon={folder.repository ? FolderGit2 : Folder} color="cream-muted" />}
              onPress={() => onChange([...trail, folder])}
            />
          ))
        ) : trail.length ? (
          <Text tone="muted" className="px-4 py-2">
            No folders in here.
          </Text>
        ) : (
          <EmptyState title={`No folders are linked on ${computer.name} yet`} />
        )
      ) : (
        <PaneLoading label="Reading the folders" problem={problem} onRetry={() => void reload()} />
      )}
      {trail.length ? null : (
        <Text
          size="meta"
          tone="muted"
          className="px-4 pt-2"
        >{`These are the folders you linked to Misty on ${computer.name}. To link another, open it in Misty there once.`}</Text>
      )}
    </View>
  );
}
