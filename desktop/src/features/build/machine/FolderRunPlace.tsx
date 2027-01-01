import { Text, OptionSelect, SettingsRow, SettingsSection } from "@misty-ui/desktop";
import { folderPlace, type MachineSize, type RunPlace } from "@misty/agent-kit/build/machines";
import { diskPathOf } from "@misty/core/project/remoteFolder";
import { useCurrentDeviceId } from "@features/account/remoteDevices";
import { OWN_COMPUTER_LINE, sizeWords, TOO_BIG } from "./machineWords";
import { changeFolderPlace, placeName, type FolderPlace } from "./runPlace";
import { folderHost, tellFailure, useMachineRead, useMachineSizes } from "./useMachine";

export function useFolderPlace(folderPath: string, on: boolean) {
  const { host, refused } = folderHost(folderPath, useCurrentDeviceId());
  const folder = diskPathOf(folderPath);
  return useMachineRead(
    on && !refused ? `place ${host} ${folder}` : null,
    () => folderPlace(folder, host),
    60_000,
    { host, folder },
  );
}

/** Where new chats in a folder run. */
export function FolderRunPlace({
  folderPath,
  name,
  git,
}: {
  folderPath: string;
  name: string;
  git: boolean;
}) {
  const { host, refused } = folderHost(folderPath, useCurrentDeviceId());
  const { data, error, put } = useFolderPlace(folderPath, true);
  const { data: sizes, error: sizesError } = useMachineSizes(host, !refused);
  if (refused) return null;
  const fits = sizes?.sizes.some((info) => info.fits);
  const cannot = sizes
    ? fits
      ? ""
      : "This computer doesn’t have enough free memory or disk"
    : (sizesError ?? "");
  const change = (next: FolderPlace) => {
    if (data)
      void changeFolderPlace(diskPathOf(folderPath), host, data, next, put).catch(tellFailure);
  };
  return (
    <SettingsSection title={`New chats in ${name}`}>
      <SettingsRow
        label="Where they run"
        description={
          error && !data ? error : data?.place === "machine" ? OWN_COMPUTER_LINE : undefined
        }
      >
        <OptionSelect
          aria-label="Where new chats run"
          value={data?.place ?? ""}
          disabled={!data}
          onValueChange={(next) => data && change({ ...data, place: next as RunPlace })}
          options={[
            { value: "folder", label: placeName.folder },
            {
              value: "worktree",
              label: placeName.worktree,
              disabled: !git,
              reason: "This folder doesn’t use Git",
            },
            {
              value: "machine",
              label: placeName.machine,
              disabled: Boolean(cannot),
              reason: cannot || undefined,
            },
          ]}
        />
      </SettingsRow>
      {data?.place === "machine" && sizes ? (
        <SettingsRow label="Computer size" sub>
          <OptionSelect
            aria-label="Computer size"
            value={data.size}
            onValueChange={(next) => change({ ...data, size: next as MachineSize })}
            options={sizes.sizes.map((info) => ({
              value: info.size,
              label: sizeWords(info),
              disabled: !info.fits,
              reason: TOO_BIG,
            }))}
          />
        </SettingsRow>
      ) : null}
      {data && data.place !== "machine" && !cannot ? (
        <div className="px-3 pb-2">
          <Text size="caption" tone="muted" wrap>
            {`Its own computer: ${OWN_COMPUTER_LINE}`}
          </Text>
        </div>
      ) : null}
    </SettingsSection>
  );
}
