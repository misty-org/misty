import { EmptyState, PaneLoading } from "@misty-ui/desktop";
import { FilesBrowser } from "./FilesBrowser";
import type { FilesPlace } from "./model";
import { useDiskGrant } from "./settings/useDiskGrant";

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
        title="Let Files open this computer"
        line="Misty asks your computer first. It never opens its own data, your keychains or system folders."
        action={{ label: "Allow access", onClick: ask, disabled: asking }}
      />
    );
  const start: FilesPlace = { kind: "recent" };
  return <FilesBrowser start={start} />;
}
