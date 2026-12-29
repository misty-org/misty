import { useState } from "react";
import { KeyRound, Plus, Trash2 } from "lucide-react";
import {
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  Field,
  Input,
  MenuItem,
  useConfirmDelete,
} from "@misty/ui";
import { askHost, attempt } from "../workflow_host";
import { useList } from "../workflow_lists";
import { Listing, matching, Name, Quiet } from "./Listing";

function SecretDialog({ name: kept, onClose }: { name: string; onClose(): void }) {
  const [name, setName] = useState(kept);
  const [value, setValue] = useState("");
  const ready = Boolean(name && value);
  const save = () =>
    void attempt(async () => {
      await askHost("secret.set", { name, value });
      onClose();
    });
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent size="sm">
        <form
          className="contents"
          onSubmit={(event) => {
            event.preventDefault();
            if (ready) save();
          }}
        >
          <DialogHeader>
            <DialogTitle>{kept || "New secret"}</DialogTitle>
            <DialogDescription>
              It is sealed on this computer. Blocks use it by its name and logs never show it.
            </DialogDescription>
          </DialogHeader>
          <div className="flex flex-col gap-3">
            <Field label="Name">
              <Input
                autoFocus={!kept}
                disabled={Boolean(kept)}
                placeholder="API_KEY"
                value={name}
                onChange={(event) =>
                  setName(event.target.value.replace(/[^\w]/g, "_").replace(/^\d+/, ""))
                }
              />
            </Field>
            <Field label={kept ? "New value" : "Value"}>
              <Input
                type="password"
                autoComplete="off"
                autoFocus={Boolean(kept)}
                value={value}
                onChange={(event) => setValue(event.target.value)}
              />
            </Field>
          </div>
          <DialogFooter>
            <Button type="submit" variant="primary" disabled={!ready}>
              {kept ? "Replace" : "Add"}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

/** Keys and passwords blocks can use without anyone seeing them again. */
export function SecretsPage() {
  const { items, problem, reload } = useList("secrets");
  const [search, setSearch] = useState("");
  const [open, setOpen] = useState<string | null>(null);
  const { confirm, dialog } = useConfirmDelete();
  return (
    <>
      <Listing
        title="Secrets"
        items={matching(
          items?.map((name) => ({ id: name, name })),
          search,
        )}
        problem={problem}
        reload={reload}
        search={search}
        onSearch={setSearch}
        onOpen={({ name }) => setOpen(name)}
        columns={[
          { title: "Name", show: ({ name }) => <Name>{name}</Name> },
          { title: "In a block", show: ({ name }) => <Quiet>{`{{${name}}}`}</Quiet> },
        ]}
        actions={
          <Button variant="primary" icon={Plus} onClick={() => setOpen("")}>
            New secret
          </Button>
        }
        empty={<EmptyState icon={KeyRound} title="No secrets yet" />}
        menu={({ name }) => (
          <MenuItem
            icon={Trash2}
            label="Delete"
            danger
            onSelect={() =>
              void confirm({
                title: "Delete this secret?",
                what: `Workflows that use ${name} stop working until it is added again.`,
                onConfirm: () => askHost("secret.delete", { name }),
              })
            }
          />
        )}
      />
      {dialog}
      {open !== null ? <SecretDialog name={open} onClose={() => setOpen(null)} /> : null}
    </>
  );
}
