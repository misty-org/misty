import { Terminal } from "lucide-react";
import { EmptyState } from "@misty/ui";
import type { ProjectGitAvailability } from "./project_access";

/** Clear guidance with platform-specific install steps when Git isn't available on this computer. */
export function MissingGitBanner({
  availability,
  onRetry,
}: {
  availability: ProjectGitAvailability;
  onRetry(): void;
}) {
  return (
    <EmptyState
      icon={Terminal}
      title="Git isn’t installed on this computer"
      line={
        availability.installSteps ??
        "Install Git, then check again to use history, branches, stashes, and diffs."
      }
      action={{ label: "Check again", onClick: onRetry }}
    />
  );
}
