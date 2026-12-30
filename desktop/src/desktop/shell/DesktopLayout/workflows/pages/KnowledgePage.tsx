import { useState } from "react";
import { BookOpen, Pencil, Plus, Trash2 } from "lucide-react";
import {
  Button,
  EmptyState,
  MenuItem,
  MenuSeparator,
  RenameItemDialog,
  useConfirmDelete,
} from "@misty/ui";
import { atText } from "@/desktop/shell/DesktopLayout/workflows/run_words";
import { askHost, type KnowledgeBase } from "@/desktop/shell/DesktopLayout/workflows/workflow_host";
import { useList } from "@/desktop/shell/DesktopLayout/workflows/workflow_lists";
import { openPlace } from "@/desktop/shell/DesktopLayout/workflows/workflow_paths";
import { Listing, matching, Name, Quiet } from "./Listing";
import { DataTabs } from "./PlaceTabs";

/** What agents and workflows can look things up in. */
export function KnowledgePage() {
  const { items, problem, reload } = useList("bases");
  const [search, setSearch] = useState("");
  const [naming, setNaming] = useState<KnowledgeBase | "new" | null>(null);
  const { confirm, dialog } = useConfirmDelete();
  const open = (id: string) => openPlace({ view: "knowledge", id });
  return (
    <>
      <Listing
        title="Knowledge bases"
        tabs={<DataTabs at="knowledge" />}
        items={matching(items, search)}
        problem={problem}
        reload={reload}
        search={search}
        onSearch={setSearch}
        onOpen={({ id }) => open(id)}
        columns={[
          { title: "Name", show: ({ name }) => <Name>{name}</Name> },
          { title: "Documents", show: ({ documents }) => <Quiet>{documents}</Quiet> },
          { title: "Created", show: ({ createdAt }) => <Quiet>{atText(createdAt)}</Quiet> },
          { title: "Last updated", show: ({ updatedAt }) => <Quiet>{atText(updatedAt)}</Quiet> },
        ]}
        actions={
          <Button variant="primary" icon={Plus} onClick={() => setNaming("new")}>
            New base
          </Button>
        }
        empty={<EmptyState icon={BookOpen} title="No knowledge bases yet" />}
        menu={(base) => (
          <>
            <MenuItem icon={Pencil} label="Rename" onSelect={() => setNaming(base)} />
            <MenuSeparator />
            <MenuItem
              icon={Trash2}
              label="Delete"
              danger
              onSelect={() =>
                void confirm({
                  title: "Delete this knowledge base?",
                  what: `${base.name} and its ${base.documents} documents are deleted from this computer.`,
                  onConfirm: () => askHost("base.delete", { id: base.id }),
                })
              }
            />
          </>
        )}
      />
      {dialog}
      {naming ? (
        <RenameItemDialog
          title={naming === "new" ? "New knowledge base" : "Rename knowledge base"}
          confirmLabel={naming === "new" ? "Create" : undefined}
          initialName={naming === "new" ? "" : naming.name}
          onClose={() => setNaming(null)}
          onConfirm={async (name) => {
            const saved = await askHost<{ id: string }>("base.save", {
              id: naming === "new" ? undefined : naming.id,
              name,
              description: naming === "new" ? "" : naming.description,
            });
            if (naming === "new") open(saved.id);
          }}
        />
      ) : null}
    </>
  );
}
