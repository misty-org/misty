import { FolderPlus } from "lucide-react";
import { ListRow, MenuItem, notify, RowGroupSection } from "@misty-ui/desktop";
import { addMachineRepository, machineRepositories } from "@misty/work/build/machines";
import { diskPathOf } from "@misty/work/project/remoteFolder";
import { useCurrentDeviceId } from "@/features/account/remoteDevices";
import { useRepositoryRegistry } from "@/desktop/shell/DesktopLayout/build-page/repositoryRegistry";
import { folderHost, useMachineAction, useMachineRead, type MachineChat } from "./useMachine";

/** The repositories copied into a chat's computer. */
export function MachineRepositories({
  chat,
  scope,
  live,
}: {
  chat: MachineChat;
  scope: string;
  live: boolean;
}) {
  const { conversation, host } = chat;
  const { data, put } = useMachineRead(
    live ? `repositories ${host} ${conversation}` : null,
    () => machineRepositories({ conversation }, host),
    20_000,
    chat,
  );
  const { busy, run } = useMachineAction();
  const currentDeviceId = useCurrentDeviceId();
  const registered = useRepositoryRegistry(scope);
  if (!data) return null;
  const inside = new Set(data.repositories.map((item) => item.folder));
  // Only a folder on the computer that runs the chat can be copied in.
  const more = registered.filter((repo) => {
    const at = folderHost(repo.path, currentDeviceId);
    return !repo.hidden && !at.refused && at.host === host && !inside.has(diskPathOf(repo.path));
  });
  const add = async (path: string, name: string) => {
    const next = await run(() =>
      addMachineRepository({ conversation, folder: diskPathOf(path) }, host),
    );
    if (!next) return;
    put(next);
    notify({ message: `${name} is in this chat’s computer` });
  };
  return (
    <RowGroupSection
      title="Repositories"
      count={data.repositories.length}
      action={
        more.length
          ? {
              label: "Add a repository",
              icon: FolderPlus,
              disabled: busy,
              menu: more.map((repo) => (
                <MenuItem
                  key={repo.id}
                  label={repo.name}
                  onSelect={() => void add(repo.path, repo.name)}
                />
              )),
            }
          : undefined
      }
    >
      {data.repositories.map((item) => (
        <ListRow
          key={item.folder}
          label={item.name}
          description={item.main ? "The chat’s own folder" : item.checkout}
        />
      ))}
    </RowGroupSection>
  );
}
