import { EmptyState, PaneLoading } from "@misty/ui";
import { FilesBrowser } from "./FilesBrowser";
import type { FilesPlace } from "./model";
import { useDiskGrant } from "./use_disk_grant";

export function FilesPage() {
  const { grant, asking, check, ask } = useDiskGrant();

  if (grant.status === "checking" || grant.status === "failed")
    return (
      <PaneLoading
        label="Checking access to your files"
        what="Files"
        error={grant.status === "failed" ? grant.message : null}
        onRetry={check}
      />
    );
  if (grant.status === "off")
    return (
      <EmptyState
        title="Let Files open your disk"
        line="Misty asks your computer first. It never opens its own data, your keychains or system folders."
        action={{ label: "Allow access", onClick: ask, disabled: asking }}
      />
    );
  if (grant.status === "system")
    return (
      <EmptyState
        title="Turn on Full Disk Access for Misty"
        action={{ label: "Open System Settings", onClick: ask, disabled: asking }}
      />
    );
  const start: FilesPlace = { kind: "recent" };
  return <FilesBrowser granted start={start} />;
}
