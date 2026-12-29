import { BottomSheet, Button, ButtonPair, ChoiceRow, GroupRow, Notice, RowGroup, Text } from "@misty/ui-native";
import { Folder } from "lucide-react-native";
import { useEffect, useMemo, useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { useChats } from "@/model/chat_store";
import { useTasks } from "@/model/task_store";
import { useWorkspaceList } from "@/model/workspace_store";
import { buildMoveMap, defaultSpaceOf, teamSpaceMap, useMoveWorkspacesPrompt, withoutSpace } from "./move_workspaces";

/** Asks once which Space each un-spaced workspace belongs in. Nothing moves until confirmed. */
export function MoveWorkspacesSheet() {
  const items = useWorkspaceList((state) => state.items);
  const loaded = useWorkspaceList((state) => state.loaded);
  const spaces = useChats((state) => state.spaces);
  const spaceId = useChats((state) => state.spaceId);
  const teams = useTasks((state) => state.teams);
  const teamsReady = useTasks((state) => state.ready);
  const { asked, open: reopened, close } = useMoveWorkspacesPrompt();
  const { doing, problem, setProblem, run } = useDoing();

  const waiting = useMemo(() => withoutSpace(items), [items]);
  const open = Boolean(loaded && spaceId && spaces.length > 0 && waiting.length > 0 && (!asked || reopened));

  useEffect(() => {
    if (open && !teamsReady && waiting.some((item) => item.projectId)) {
      void useTasks.getState().load();
    }
  }, [open, teamsReady, waiting]);

  const validSpaceIds = useMemo(() => new Set(spaces.map((space) => space.id)), [spaces]);
  const teamSpaces = useMemo(() => teamSpaceMap(teams), [teams]);
  const [picked, setPicked] = useState<ReadonlyMap<string, string>>(new Map());
  const [editingId, setEditingId] = useState<string>();

  const spaceNameOf = (id: string) => spaces.find((space) => space.id === id)?.name ?? "This Space";
  const targetOf = (item: (typeof waiting)[number]) => {
    const chosen = picked.get(item.id);
    return chosen && validSpaceIds.has(chosen)
      ? chosen
      : defaultSpaceOf(item, teamSpaces, spaceId, validSpaceIds);
  };

  const editing = editingId ? waiting.find((item) => item.id === editingId) : undefined;
  const dismiss = () => {
    setEditingId(undefined);
    setProblem(undefined);
    close();
  };

  const confirm = () =>
    void run("move", async () => {
      const targets = buildMoveMap(waiting, picked, teamSpaces, spaceId, validSpaceIds);
      await useWorkspaceList.getState().moveToSpaces(targets);
      setEditingId(undefined);
      setPicked(new Map());
      close();
    });

  return (
    <BottomSheet
      open={open}
      onClose={dismiss}
      title={editing ? `Space for ${editing.name}` : "Put your workspaces in a Space"}
      footer={
        editing ? (
          <View className="px-3 pt-2">
            <Button size="lg" variant="secondary" label="Back" onPress={() => setEditingId(undefined)} />
          </View>
        ) : (
          <ButtonPair className="px-3 pt-2">
            <Button size="lg" variant="secondary" label="Keep for later" disabled={Boolean(doing)} onPress={dismiss} />
            <Button size="lg" variant="primary" label="Move workspaces" busy={Boolean(doing)} onPress={confirm} />
          </ButtonPair>
        )
      }
    >
      <View className="gap-3 pb-3">
        {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
        {editing ? (
          <RowGroup>
            {spaces.map((space) => (
              <ChoiceRow
                key={space.id}
                label={space.name}
                selected={targetOf(editing) === space.id}
                onPress={() => {
                  setPicked((now) => new Map(now).set(editing.id, space.id));
                  setEditingId(undefined);
                }}
              />
            ))}
          </RowGroup>
        ) : (
          <>
            <Text size="meta" tone="muted" className="px-4">
              Work now shows one Space at a time. Your folders stay where they are.
            </Text>
            <RowGroup note={spaces.length > 1 ? "Tap a workspace to pick a different Space." : undefined}>
              {waiting.map((item) => (
                <GroupRow
                  key={item.id}
                  icon={Folder}
                  label={item.name}
                  value={spaceNameOf(targetOf(item))}
                  acts={spaces.length <= 1}
                  onPress={spaces.length > 1 ? () => setEditingId(item.id) : undefined}
                />
              ))}
            </RowGroup>
          </>
        )}
      </View>
    </BottomSheet>
  );
}
