import { useMemo, useState } from "react";
import { KeyRound, Pencil, Plus, Trash2 } from "lucide-react";
import {
  Button,
  CollectionFilterMenu,
  EmptyState,
  ErrorState,
  FramedBar,
  FramedPage,
  ListRow,
  MenuItem,
  PaneLoading,
  RowGroupSection,
  RowGroupStack,
  SearchField,
  Text,
  useConfirmDelete,
} from "@misty/ui";
import type { ServiceInfo } from "@misty/workflows";
import { ServiceIcon } from "../BlockIcon";
import { AccountDialog } from "../fields/AccountDialog";
import { newWorkflow } from "../workflow_actions";
import { addAfter, emptyWorkflow } from "../workflow_graph";
import { askHost, type Account } from "../workflow_host";
import { useList } from "../workflow_lists";

const everything = "all";
const connected = "connected";

const shortened: Record<string, string> = { ai: "AI", hr: "HR", devops: "DevOps" };
const titleOf = (group: string) =>
  shortened[group] ?? group.charAt(0).toUpperCase() + group.slice(1);

/** Every service workflows can use, and the person's accounts of them. */
export function IntegrationsPage() {
  const { items: services, problem, reload } = useList("services");
  const accounts = useList("accounts").items;
  const [search, setSearch] = useState("");
  const [group, setGroup] = useState(everything);
  const [open, setOpen] = useState<ServiceInfo | null>(null);
  const names = useMemo(
    () => [...new Set((services ?? []).map((service) => service.group))].sort(),
    [services],
  );
  const word = search.trim().toLowerCase();
  const shown = (services ?? []).filter(
    (service) =>
      (group === everything ||
        (group === connected
          ? accounts?.some((account) => account.service === service.type)
          : service.group === group)) &&
      (!word ||
        service.name.toLowerCase().includes(word) ||
        (word.length > 2 && service.description.toLowerCase().includes(word))),
  );
  return (
    <FramedPage
      autoSaveId="misty.workflow-integrations"
      header={
        <FramedBar
          aria-label="Integrations"
          start={
            <SearchField
              aria-label="Search integrations"
              placeholder="Search integrations"
              value={search}
              onChange={(event) => setSearch(event.target.value)}
            />
          }
        >
          <CollectionFilterMenu
            label="Filter integrations"
            active={group !== everything}
            onReset={() => setGroup(everything)}
            groups={[
              {
                label: "Show",
                value: group,
                defaultValue: everything,
                onChange: setGroup,
                options: [
                  { value: everything, label: "Everything" },
                  { value: connected, label: "With an account" },
                  ...names.map((name) => ({ value: name, label: titleOf(name) })),
                ],
              },
            ]}
          />
        </FramedBar>
      }
      end={
        open
          ? {
              id: "integration",
              label: open.name,
              width: 380,
              minWidth: 300,
              onClose: () => setOpen(null),
              content: (
                <ServiceDetails
                  key={open.type}
                  service={open}
                  accounts={(accounts ?? []).filter((account) => account.service === open.type)}
                />
              ),
            }
          : undefined
      }
    >
      {problem && !services ? (
        <ErrorState
          title="Integrations couldn’t load"
          line={problem}
          explain
          action={{ label: "Try again", onClick: reload }}
        />
      ) : !services ? (
        <PaneLoading label="Opening the integrations" />
      ) : !shown.length ? (
        <EmptyState title={group === connected && !word ? "No accounts yet" : "Nothing matches"} />
      ) : (
        <div className="misty-scrollbar-rounded h-full overflow-y-auto px-3 pb-6">
          <RowGroupStack>
            {names
              .map((name) => ({ name, own: shown.filter((service) => service.group === name) }))
              .filter(({ own }) => own.length)
              .map(({ name, own }) => (
                <RowGroupSection key={name} title={titleOf(name)} count={own.length}>
                  <div className="grid grid-cols-[repeat(auto-fill,minmax(--spacing(72),1fr))] gap-x-3">
                    {own.map((service) => (
                      <ListRow
                        key={service.type}
                        leading={<ServiceIcon service={service} large />}
                        label={service.name}
                        description={service.description}
                        selected={open?.type === service.type}
                        onOpen={() => setOpen(service)}
                      />
                    ))}
                  </div>
                </RowGroupSection>
              ))}
          </RowGroupStack>
        </div>
      )}
    </FramedPage>
  );
}

function ServiceDetails({
  service,
  accounts,
}: {
  service: ServiceInfo;
  accounts: readonly Account[];
}) {
  const [editing, setEditing] = useState<Account | "new" | null>(null);
  const { confirm, dialog } = useConfirmDelete();
  const start = () => {
    const empty = emptyWorkflow(service.name);
    const first = Object.keys(empty.blocks)[0];
    const { workflow } = addAfter(empty, { type: service.type, name: service.name }, first);
    void newWorkflow(workflow);
  };
  return (
    <div className="misty-scrollbar-rounded flex h-full flex-col gap-4 overflow-y-auto p-4">
      <div className="flex items-center gap-3">
        <ServiceIcon service={service} large />
        <Text size="body" weight="medium">
          {service.name}
        </Text>
      </div>
      <Text size="control" tone="muted" wrap>
        {service.description}
      </Text>
      <div className="flex gap-2">
        {service.account ? (
          <Button variant="primary" icon={Plus} onClick={() => setEditing("new")}>
            Connect
          </Button>
        ) : null}
        <Button variant="secondary" onClick={start}>
          Use in a new workflow
        </Button>
      </div>
      {service.account ? (
        <RowGroupSection title="Accounts" count={accounts.length || undefined}>
          {accounts.length ? (
            accounts.map((account) => (
              <ListRow
                key={account.id}
                label={account.name}
                leading={<KeyRound />}
                onOpen={() => setEditing(account)}
                menu={
                  <>
                    <MenuItem icon={Pencil} label="Change" onSelect={() => setEditing(account)} />
                    <MenuItem
                      icon={Trash2}
                      label="Remove"
                      danger
                      onSelect={() =>
                        void confirm({
                          title: "Remove this account?",
                          what: `Its sign-in is deleted from this computer. Workflows that use ${account.name} stop working.`,
                          confirmLabel: "Remove",
                          onConfirm: () => askHost("account.delete", { id: account.id }),
                        })
                      }
                    />
                  </>
                }
              />
            ))
          ) : (
            <Text size="meta" tone="muted" className="px-2">
              None yet
            </Text>
          )}
        </RowGroupSection>
      ) : (
        <Text size="meta" tone="muted" wrap>
          It needs no account. If it asks for a key, keep that as a secret and use its name in the
          block.
        </Text>
      )}
      {dialog}
      {editing ? (
        <AccountDialog
          service={service}
          account={editing === "new" ? undefined : editing}
          onClose={() => setEditing(null)}
        />
      ) : null}
    </div>
  );
}
