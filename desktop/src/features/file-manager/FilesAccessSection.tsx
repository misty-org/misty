import { Button, ErrorState, PaneLoading } from "@misty/ui";
import { disk } from "@/features/files";
import { DesktopSettingsRow as SettingsRow, type SettingsContentProps } from "@/features/settings";
import { FilesDeviceRows } from "./FilesDeviceRows";
import { useDiskGrant } from "./use_disk_grant";

export function FilesAccessSection(props: SettingsContentProps) {
  const { grant, asking, check, ask, revoke } = useDiskGrant();
  if (grant.status === "checking") return <PaneLoading label="Access to this computer" inline />;
  if (grant.status === "failed")
    return (
      <ErrorState
        inline
        title="Access couldn't be checked"
        line={grant.message}
        action={{ label: "Try again", variant: "secondary", onClick: check }}
      />
    );
  const off = grant.status === "off";
  return (
    <>
      <SettingsRow
        label="Let Files open this computer"
        description={
          off
            ? "Files can't show anything on this computer until you allow it."
            : "Files shows and changes the files you can reach. Agents still have to ask."
        }
      >
        <Button disabled={props.working || asking} onClick={off ? ask : revoke}>
          {off ? "Allow access" : "Turn off"}
        </Button>
      </SettingsRow>
      {grant.status === "system" ? (
        <SettingsRow
          label="Full Disk Access"
          description="macOS keeps some folders closed to Misty until you turn this on."
        >
          <Button disabled={props.working} onClick={() => void disk.openFullDiskSettings()}>
            Open Full Disk Access
          </Button>
        </SettingsRow>
      ) : null}
      {off ? null : <FilesDeviceRows working={props.working} />}
    </>
  );
}
