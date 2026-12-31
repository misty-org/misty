import { useRef, useState } from "react";
import { Download, File as FileIcon, Pencil, Trash2, Upload } from "lucide-react";
import {
  Button,
  CodeBlock,
  EmptyState,
  FileInput,
  MenuItem,
  MenuSeparator,
  PaneLoading,
  RenameItemDialog,
  useConfirmDelete,
} from "@misty-ui/desktop";
import { atText } from "@/desktop/shell/DesktopLayout/workflows/runWords";
import { download } from "@/desktop/shell/DesktopLayout/workflows/workflowFiles";
import {
  addFile,
  askHost,
  attempt,
  type StoredFile,
} from "@/desktop/shell/DesktopLayout/workflows/workflowHost";
import { useList } from "@/desktop/shell/DesktopLayout/workflows/workflowLists";
import { Listing, matching, Name, Quiet, sizeText } from "./Listing";
import { DataTabs } from "./PlaceTabs";

interface Read {
  content?: string;
  base64?: string;
}

/** Files that workflows read and write. */
export function FilesPage() {
  const { items, problem, reload } = useList("files");
  const [search, setSearch] = useState("");
  const [naming, setNaming] = useState<StoredFile | null>(null);
  const [shown, setShown] = useState<{ file: StoredFile; read?: Read } | null>(null);
  const { confirm, dialog } = useConfirmDelete();
  const input = useRef<HTMLInputElement>(null);
  const open = async (file: StoredFile) => {
    setShown({ file });
    const read = await attempt(() => askHost<Read>("file.get", { id: file.id }));
    setShown((now) => (now?.file.id === file.id ? (read ? { file, read } : null) : now));
  };
  return (
    <>
      <Listing
        title="Files"
        tabs={<DataTabs at="files" />}
        items={matching(items, search)}
        problem={problem}
        reload={reload}
        search={search}
        onSearch={setSearch}
        onOpen={(file) => void open(file)}
        selected={shown?.file.id}
        columns={[
          { title: "Name", show: ({ name }) => <Name>{name}</Name>, sort: ({ name }) => name },
          {
            title: "Size",
            show: ({ size }) => <Quiet>{sizeText(size)}</Quiet>,
            sort: ({ size }) => size,
          },
          {
            title: "Added",
            show: ({ createdAt }) => <Quiet>{atText(createdAt)}</Quiet>,
            sort: ({ createdAt }) => createdAt,
          },
          {
            title: "Last updated",
            show: ({ updatedAt }) => <Quiet>{atText(updatedAt)}</Quiet>,
            sort: ({ updatedAt }) => updatedAt,
          },
        ]}
        actions={
          <Button variant="primary" icon={Upload} onClick={() => input.current?.click()}>
            Add files
          </Button>
        }
        empty={<EmptyState icon={FileIcon} title="No files yet" />}
        menu={(file) => (
          <>
            <MenuItem
              icon={Download}
              label="Download"
              onSelect={() =>
                void attempt(async () => {
                  const read = await askHost<Read>("file.get", { id: file.id });
                  const bytes =
                    read.content ??
                    Uint8Array.from(atob(read.base64 ?? ""), (char) => char.charCodeAt(0));
                  // The background program shortens an answer that is too long for a window.
                  if (new Blob([bytes]).size < file.size)
                    throw new Error("This file is too large to download from here.");
                  download(file.name, bytes, "application/octet-stream");
                })
              }
            />
            <MenuItem icon={Pencil} label="Rename" onSelect={() => setNaming(file)} />
            <MenuSeparator />
            <MenuItem
              icon={Trash2}
              label="Delete"
              danger
              onSelect={() =>
                void confirm({
                  title: "Delete this file?",
                  what: `${file.name} is deleted from this computer.`,
                  onConfirm: async () => {
                    await askHost("file.delete", { id: file.id });
                    setShown(null);
                  },
                })
              }
            />
          </>
        )}
        end={
          shown
            ? {
                id: "file",
                label: shown.file.name,
                width: 420,
                minWidth: 300,
                onClose: () => setShown(null),
                content: !shown.read ? (
                  <PaneLoading label="Opening the file" />
                ) : shown.read.content === undefined ? (
                  <EmptyState title="There is no preview for this file" />
                ) : (
                  <div className="misty-scrollbar-rounded h-full overflow-y-auto p-3">
                    <CodeBlock code={shown.read.content} wrap />
                  </div>
                ),
              }
            : undefined
        }
      />
      <FileInput
        ref={input}
        multiple
        onChange={(event) => {
          const files = [...(event.target.files ?? [])];
          event.target.value = "";
          void (async () => {
            for (const file of files) await attempt(() => addFile(file));
          })();
        }}
      />
      {dialog}
      {naming ? (
        <RenameItemDialog
          title="Rename file"
          initialName={naming.name}
          onClose={() => setNaming(null)}
          onConfirm={(name) => askHost("file.rename", { id: naming.id, name })}
        />
      ) : null}
    </>
  );
}
