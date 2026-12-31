import { EmptyState } from "@misty-ui/desktop";
import { GlobalCreateSpaceDialog } from "./GlobalCreateSpaceDialog";
import { JoinWithInvite } from "./JoinWithInvite";

export function NoSpaces() {
  return (
    <GlobalCreateSpaceDialog>
      {(create) => <NoSpacesYet onCreate={create} />}
    </GlobalCreateSpaceDialog>
  );
}

function NoSpacesYet({ onCreate }: { onCreate(): void }) {
  return (
    <div className="flex h-full min-h-0 flex-col items-center justify-center gap-2">
      <EmptyState inline title="No Spaces yet" action={{ label: "New Space", onClick: onCreate }} />
      <JoinWithInvite />
    </div>
  );
}
