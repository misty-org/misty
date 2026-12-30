import { useMemo, useState } from "react";
import { FileText, Link2, Plus, Unlink } from "lucide-react";
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  IconButton,
  ListRow,
  MenuItem,
  MenuTrigger,
  Text,
  Badge,
  notify,
} from "@misty/ui";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact } from "@/features/spaces/artifacts/artifact_events";
import type { Artifact, ArtifactDocType } from "@/features/spaces/artifacts/artifact_types";
import { DOC_TYPE_LIST, docTypeMeta } from "@/features/spaces/artifacts/doc_types";
import { useSpaceArtifacts } from "@/features/spaces/artifacts/use_space_artifacts";
import { startLibraryItem } from "@/features/spaces/library/library_new";
import { titleOf } from "@/features/spaces/library/library_shelf";
import { libraryItemPath } from "@/features/spaces/rooms/room_kinds";

export function TaskDocumentsSection({
  spaceId,
  taskId,
  taskTitle,
  editable,
}: {
  spaceId: string;
  taskId: string;
  taskTitle: string;
  editable: boolean;
}) {
  const { artifacts } = useSpaceArtifacts(spaceId);
  const [linking, setLinking] = useState(false);

  const linked = useMemo(
    () =>
      artifacts
        .filter((item) => item.task_id === taskId && !item.trashed_at)
        .sort((a, b) => b.updated_at.localeCompare(a.updated_at)),
    [artifacts, taskId],
  );

  const candidates = useMemo(
    () =>
      artifacts
        .filter((item) => item.task_id !== taskId && !item.trashed_at && !item.page_id)
        .slice(0, 40),
    [artifacts, taskId],
  );

  const createTyped = (docType: ArtifactDocType) => {
    const meta = docTypeMeta(docType);
    const title = `${taskTitle.slice(0, 80)} — ${meta?.shortLabel ?? docType}`;
    const { placeholder, making } = startLibraryItem(spaceId, "page", {
      shared: true,
      docType,
      taskId,
      title,
    });
    requestOpenRoute(libraryItemPath(placeholder));
    making.catch((cause: unknown) =>
      notify({
        message:
          cause instanceof Error && cause.message ? cause.message : "Could not create document.",
        tone: "error",
      }),
    );
  };

  const linkExisting = async (item: Artifact) => {
    try {
      const updated = await artifactsAPI.place(spaceId, item.id, { task_id: taskId });
      announceArtifact(updated);
      setLinking(false);
    } catch (cause) {
      notify({
        message:
          cause instanceof Error && cause.message ? cause.message : "Could not link document.",
        tone: "error",
      });
    }
  };

  const unlink = async (item: Artifact) => {
    try {
      const updated = await artifactsAPI.place(spaceId, item.id, { task_id: "" });
      announceArtifact(updated);
    } catch (cause) {
      notify({
        message:
          cause instanceof Error && cause.message ? cause.message : "Could not unlink document.",
        tone: "error",
      });
    }
  };

  return (
    <section aria-label="Task documents" className="flex flex-col gap-1.5">
      <div className="flex items-center justify-between gap-2">
        <Text size="meta" weight="medium" tone="muted">
          Documents{linked.length ? ` (${linked.length})` : ""}
        </Text>
        {editable ? (
          <div className="flex items-center gap-1">
            {candidates.length > 0 ? (
              <DropdownMenu open={linking} onOpenChange={setLinking}>
                <MenuTrigger iconOnly icon={Link2} label="Link existing document" />
                <DropdownMenuContent align="end" className="max-h-72 overflow-y-auto">
                  {candidates.map((item) => (
                    <MenuItem
                      key={item.id}
                      label={titleOf(item)}
                      onSelect={() => void linkExisting(item)}
                    />
                  ))}
                </DropdownMenuContent>
              </DropdownMenu>
            ) : null}
            <DropdownMenu>
              <MenuTrigger icon={Plus} label="New task document" value="Add doc" />
              <DropdownMenuContent align="end">
                {DOC_TYPE_LIST.map((entry) => (
                  <MenuItem
                    key={entry.type}
                    icon={entry.icon}
                    label={`New ${entry.shortLabel}`}
                    onSelect={() => createTyped(entry.type)}
                  />
                ))}
              </DropdownMenuContent>
            </DropdownMenu>
          </div>
        ) : null}
      </div>
      {linked.length ? (
        <div className="flex flex-col gap-0.5">
          {linked.map((item) => {
            const meta = docTypeMeta(item.doc_type);
            return (
              <ListRow
                key={item.id}
                leading={meta?.icon ?? FileText}
                label={titleOf(item)}
                trailing={
                  <span className="flex items-center gap-1.5">
                    {meta ? <Badge variant="outline">{meta.shortLabel}</Badge> : null}
                    {editable ? (
                      <IconButton
                        label={`Unlink ${titleOf(item)}`}
                        onClick={(event) => {
                          event.stopPropagation();
                          void unlink(item);
                        }}
                      >
                        <Unlink />
                      </IconButton>
                    ) : null}
                  </span>
                }
                onOpen={() => requestOpenRoute(libraryItemPath(item))}
              />
            );
          })}
        </div>
      ) : editable ? (
        <div className="flex flex-wrap gap-1">
          {DOC_TYPE_LIST.slice(0, 5).map((entry) => (
            <Button
              key={entry.type}
              size="sm"
              variant="quiet"
              icon={entry.icon}
              onClick={() => createTyped(entry.type)}
            >
              {entry.shortLabel}
            </Button>
          ))}
        </div>
      ) : null}
    </section>
  );
}
