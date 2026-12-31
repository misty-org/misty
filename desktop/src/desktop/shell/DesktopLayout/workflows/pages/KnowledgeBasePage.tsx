import { useCallback, useEffect, useRef, useState } from "react";
import { ArrowLeft, Trash2, Upload } from "lucide-react";
import {
  Button,
  EmptyState,
  ErrorState,
  FileInput,
  IconButton,
  MenuItem,
  PaneLoading,
  Surface,
  Text,
  useConfirmDelete,
} from "@misty-ui/desktop";
import { atText } from "@/desktop/shell/DesktopLayout/workflows/runWords";
import {
  askHost,
  attempt,
  onWorkflowEvent,
} from "@/desktop/shell/DesktopLayout/workflows/workflowHost";
import { useList } from "@/desktop/shell/DesktopLayout/workflows/workflowLists";
import { openPlace } from "@/desktop/shell/DesktopLayout/workflows/workflowPaths";
import { documentText } from "./documentText";
import { Listing, matching, Name, Quiet, sizeText } from "./Listing";

interface Document {
  id: string;
  name: string;
  size: number;
  createdAt: number;
}
interface Found {
  content: string;
  documentName: string;
  documentId: string;
  score: number;
}

/** The documents of one knowledge base. A search shows the parts an agent would be given. */
export function KnowledgeBasePage({ id }: { id: string }) {
  const { items: bases, problem, reload } = useList("bases");
  const base = bases?.find((each) => each.id === id);
  const [documents, setDocuments] = useState<Document[]>();
  const [search, setSearch] = useState("");
  const [found, setFound] = useState<Found[]>([]);
  const [open, setOpen] = useState<{ id: string; name: string; content?: string } | null>(null);
  const [adding, setAdding] = useState(false);
  const { confirm, dialog } = useConfirmDelete();
  const input = useRef<HTMLInputElement>(null);

  const read = useCallback(async () => {
    const got = await attempt(() => askHost<Document[]>("documents", { base: id }));
    if (got) setDocuments(got);
  }, [id]);
  useEffect(() => {
    void read();
    return onWorkflowEvent((event) => {
      if (event.kind === "changed" && event.what === "knowledge") void read();
    });
  }, [read]);
  useEffect(() => {
    const query = search.trim();
    if (query.length < 2) {
      setFound([]);
      return;
    }
    let live = true;
    const timer = setTimeout(
      () =>
        void askHost<Found[]>("knowledge.search", { base: id, query, limit: 8 })
          .then((got) => live && setFound(got))
          .catch(() => undefined),
      250,
    );
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [id, search]);

  if (!base)
    return problem ? (
      <ErrorState
        title="Knowledge bases couldn’t load"
        line={problem}
        explain
        action={{ label: "Try again", onClick: reload }}
      />
    ) : bases ? (
      <EmptyState title="This knowledge base is gone" />
    ) : (
      <PaneLoading label="Opening the knowledge base" />
    );

  const show = async (document: { id: string; name: string }) => {
    setOpen(document);
    const got = await attempt(() =>
      askHost<{ id: string; name: string; content: string }>("document", { id: document.id }),
    );
    setOpen((now) => (now?.id === document.id ? (got ?? null) : now));
  };
  const matches = matching(documents, search);
  const parts = found.length ? (
    <section aria-label="Found in the documents" className="flex flex-col gap-2 pt-4">
      <Text size="caption" tone="muted">
        Found in the documents
      </Text>
      {found.map((part, index) => (
        <Surface key={index} tone="faint" radius="lg" className="flex flex-col gap-1 p-3">
          <Text size="meta" tone="muted">
            {part.documentName}
          </Text>
          <Text size="control" wrap className="whitespace-pre-wrap">
            {part.content}
          </Text>
        </Surface>
      ))}
    </section>
  ) : null;

  return (
    <>
      <Listing
        title={base.name}
        // Its documents may not match by name while their words do.
        items={matches?.length || !parts ? matches : documents}
        reload={() => void read()}
        search={search}
        onSearch={setSearch}
        onOpen={(document) => void show(document)}
        selected={open?.id}
        columns={[
          { title: "Name", show: ({ name }) => <Name>{name}</Name> },
          { title: "Size", show: ({ size }) => <Quiet>{sizeText(size)}</Quiet> },
          { title: "Added", show: ({ createdAt }) => <Quiet>{atText(createdAt)}</Quiet> },
        ]}
        more={parts}
        actions={
          <>
            <IconButton
              label="All knowledge bases"
              onClick={() => openPlace({ view: "knowledge" })}
            >
              <ArrowLeft />
            </IconButton>
            <Button
              variant="primary"
              icon={Upload}
              disabled={adding}
              onClick={() => input.current?.click()}
            >
              Add documents
            </Button>
          </>
        }
        empty={<EmptyState title="No documents yet" />}
        menu={(document) => (
          <MenuItem
            icon={Trash2}
            label="Delete"
            danger
            onSelect={() =>
              void confirm({
                title: "Delete this document?",
                what: `${document.name} is deleted from ${base.name}.`,
                onConfirm: async () => {
                  await askHost("document.delete", { id: document.id });
                  setOpen(null);
                },
              })
            }
          />
        )}
        end={
          open
            ? {
                id: "document",
                label: open.name,
                width: 420,
                minWidth: 300,
                onClose: () => setOpen(null),
                content:
                  open.content === undefined ? (
                    <PaneLoading label="Opening the document" />
                  ) : (
                    <div className="misty-scrollbar-rounded h-full overflow-y-auto p-4">
                      <Text size="control" wrap className="whitespace-pre-wrap select-text">
                        {open.content}
                      </Text>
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
          setAdding(true);
          void (async () => {
            for (const file of files)
              await attempt(async () =>
                askHost("document.add", {
                  base: id,
                  name: file.name,
                  content: await documentText(file),
                }),
              );
            setAdding(false);
          })();
        }}
      />
      {dialog}
    </>
  );
}
