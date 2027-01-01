import type { ReactNode } from "react";
import {
  Badge,
  Button,
  DialogBody,
  DialogFooter,
  ListRow,
  OptionSelect,
  RowGroup,
  Text,
} from "@misty-ui/desktop";
import type { CliSessionFolderGroup } from "@api/native/sessionImport";
import { normalizeRepositoryPath } from "./repositoryRegistry";

export const KEEP_ORIGINAL_TARGET = "__keep_original__";

export function SessionImportConfirmStep(props: {
  embedded?: boolean;
  selectedGroups: readonly CliSessionFolderGroup[];
  selectedCount: number;
  repoPathsInBuild: ReadonlySet<string>;
  linkedFolders: ReadonlySet<string>;
  grantingFolder: string | null;
  folderOverrides: Readonly<Record<string, string>>;
  remapOptions: ReadonlyArray<{ value: string; label: string }>;
  onGrantFolder: (folderPath: string) => void;
  onOverrideFolder: (groupKey: string, target: string) => void;
  /** The other things that come along, and how many. */
  setup: ReactNode;
  setupCount: number;
  onBack: () => void;
  onImport: () => void;
}) {
  const body = (
    <>
      {props.selectedCount > 0 ? (
        <>
          <RowGroup>
            {props.selectedGroups.map((group) => {
              const normalized = group.folder ? normalizeRepositoryPath(group.folder) : "";
              const inBuild = Boolean(normalized && props.repoPathsInBuild.has(normalized));
              const linked = Boolean(normalized && props.linkedFolders.has(normalized));
              const countText =
                group.sessions.length === 1 ? "1 chat" : `${group.sessions.length} chats`;
              return (
                <ListRow
                  key={group.key}
                  label={group.folderName}
                  description={group.folder ? `${countText}, ${group.folder}` : countText}
                  badge={
                    inBuild ? (
                      <Badge tone="green">In Build</Badge>
                    ) : group.folderExists ? (
                      <Badge tone="blue">Add to Build</Badge>
                    ) : (
                      <Badge tone="amber">Folder missing</Badge>
                    )
                  }
                  trailing={
                    group.folderExists && !linked ? (
                      <Button
                        type="button"
                        size="sm"
                        variant="secondary"
                        disabled={props.grantingFolder === normalized}
                        onClick={(event) => {
                          event.stopPropagation();
                          props.onGrantFolder(normalized);
                        }}
                      >
                        Allow access
                      </Button>
                    ) : !group.folderExists ? (
                      <div className="w-44" onClick={(event) => event.stopPropagation()}>
                        <OptionSelect
                          aria-label={`Target folder for ${group.folderName}`}
                          value={props.folderOverrides[group.key] ?? KEEP_ORIGINAL_TARGET}
                          options={props.remapOptions}
                          onValueChange={(value) => props.onOverrideFolder(group.key, value)}
                        />
                      </div>
                    ) : undefined
                  }
                />
              );
            })}
          </RowGroup>
          <Text size="meta" tone="muted" wrap>
            Known secrets are redacted before saving. Sessions imported into their original folder
            keep their CLI session link so follow-up messages can resume in place.
          </Text>
        </>
      ) : null}
      {props.setup}
    </>
  );

  if (props.embedded) {
    return <div className="grid gap-3 py-1">{body}</div>;
  }

  return (
    <>
      <DialogBody className="grid gap-3 py-1">{body}</DialogBody>
      <DialogFooter
        start={
          <Text size="meta" tone="muted">
            {props.selectedCount + props.setupCount} to import
          </Text>
        }
      >
        <Button type="button" size="md" variant="secondary" onClick={props.onBack}>
          Back
        </Button>
        <Button type="button" size="md" variant="primary" onClick={props.onImport}>
          Import
        </Button>
      </DialogFooter>
    </>
  );
}
