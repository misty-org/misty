import { Copy, Plus, Trash2 } from "lucide-react";
import { useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  Input,
  ListRow,
  MenuItem,
  RowGroup,
  SectionHeading,
  notify,
} from "@misty/ui";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { failed } from "./task_errors";
import { tasksAPI } from "./tasks_api";
import { type SpaceTask, type TaskLink } from "./task_types";

function linkHost(url: string) {
  try {
    const parsed = new URL(url);
    if (parsed.protocol === "http:" || parsed.protocol === "https:")
      return parsed.host.replace(/^www\./, "");
    return parsed.protocol.replace(/:$/, "");
  } catch {
    return url;
  }
}

export function AddLinkDialog({
  onAdd,
  onClose,
}: {
  onAdd(url: string, title: string): Promise<unknown>;
  onClose(): void;
}) {
  const [url, setUrl] = useState("");
  const [title, setTitle] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const submit = async () => {
    const raw = url.trim();
    if (!raw || busy) return;
    const href = /^[a-z][a-z0-9+.-]*:/i.test(raw) ? raw : `https://${raw}`;
    setBusy(true);
    setError("");
    try {
      await onAdd(href, title.trim());
      onClose();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "The link couldn't be added.");
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : onClose())}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Add link</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          <Field label="Link" error={error || undefined}>
            <Input
              autoFocus
              value={url}
              placeholder="https://"
              onChange={(event) => setUrl(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") void submit();
              }}
            />
          </Field>
          <Field label="Title">
            <Input
              value={title}
              maxLength={200}
              onChange={(event) => setTitle(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") void submit();
              }}
            />
          </Field>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={!url.trim() || busy} onClick={() => void submit()}>
            Add link
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function TaskLinks({
  spaceId,
  task,
  links,
  editable,
  onAdd,
  onChanged,
}: {
  spaceId: string;
  task: SpaceTask;
  links: TaskLink[];
  editable: boolean;
  onAdd(): void;
  onChanged(): void;
}) {
  const remove = (link: TaskLink) =>
    void tasksAPI
      .removeLink(spaceId, task.id, link.id)
      .then(onChanged, failed("The link couldn't be removed."));
  const copy = (link: TaskLink) =>
    void navigator.clipboard.writeText(link.url).then(
      () => notify({ message: "Link copied" }),
      () => notify({ message: "The link couldn't be copied", tone: "error" }),
    );
  if (!links.length && !editable) return null;
  return (
    <section aria-label="Links" className="flex flex-col" data-task-section="links">
      <SectionHeading
        title="Links"
        as="h3"
        count={links.length}
        action={editable ? { label: "Add link", icon: Plus, onSelect: onAdd } : undefined}
      />
      {links.length ? (
        <RowGroup>
          {links.map((link) => (
            <ListRow
              key={link.id}
              label={link.title || linkHost(link.url)}
              description={link.title ? linkHost(link.url) : undefined}
              onOpen={() => void openExternalLink(link.url)}
              menu={
                <>
                  <MenuItem icon={Copy} label="Copy link" onSelect={() => copy(link)} />
                  {editable ? (
                    <MenuItem icon={Trash2} label="Remove" danger onSelect={() => remove(link)} />
                  ) : null}
                </>
              }
            />
          ))}
        </RowGroup>
      ) : null}
    </section>
  );
}
