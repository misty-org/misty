import { useMemo, useState } from "react";
import { KeyRound, Pencil, Plus, Trash2 } from "lucide-react";
import {
  Button,
  EmptyState,
  Field,
  MenuItem,
  SearchablePicker,
  Switch,
  Text,
  useConfirmDelete,
} from "@misty-ui/desktop";
import type { ServiceInfo } from "@misty/workflows";
import { ServiceIcon } from "@/desktop/shell/DesktopLayout/workflows/BlockIcon";
import { AccountDialog } from "@/desktop/shell/DesktopLayout/workflows/fields/AccountDialog";
import {
  askHost,
  attempt,
  type Account,
} from "@/desktop/shell/DesktopLayout/workflows/workflowHost";
import { useList } from "@/desktop/shell/DesktopLayout/workflows/workflowLists";
import { Listing, Name, Quiet } from "./Listing";
import { SignInTabs } from "./PlaceTabs";

/** The person's accounts of the services workflows use, and where agents answer by themselves. */
export function AccountsPage() {
  const { items: accounts, problem, reload } = useList("accounts");
  const services = useList("services").items;
  const places = useList("places").items ?? [];
  const [search, setSearch] = useState("");
  const [openId, setOpenId] = useState("");
  const [editing, setEditing] = useState<{ service: ServiceInfo; account?: Account } | null>(null);
  const { confirm, dialog } = useConfirmDelete();
  const byType = useMemo(
    () => new Map((services ?? []).map((service) => [service.type, service])),
    [services],
  );
  const serviceName = ({ service }: Account) => byType.get(service)?.name ?? service;
  const word = search.trim().toLowerCase();
  const shown = accounts?.filter(
    (account) =>
      !word ||
      account.name.toLowerCase().includes(word) ||
      serviceName(account).toLowerCase().includes(word),
  );
  const open = accounts?.find((account) => account.id === openId);
  const openService = open && byType.get(open.service);
  const change = (account: Account) => {
    const service = byType.get(account.service);
    if (service) setEditing({ service, account });
  };
  const remove = (account: Account) =>
    void confirm({
      title: "Remove this account?",
      what: `Its sign-in is deleted from this computer. Workflows that use ${account.name} stop working.`,
      confirmLabel: "Remove",
      onConfirm: () => askHost("account.delete", { id: account.id }),
    });
  return (
    <>
      <Listing
        title="Accounts"
        tabs={<SignInTabs at="accounts" />}
        items={shown}
        problem={problem}
        reload={reload}
        search={search}
        onSearch={setSearch}
        onOpen={({ id }) => setOpenId(id)}
        selected={open?.id}
        columns={[
          {
            title: "Name",
            show: (account) => {
              const service = byType.get(account.service);
              return (
                <>
                  {service ? <ServiceIcon service={service} /> : null}
                  <Name>{account.name}</Name>
                </>
              );
            },
          },
          { title: "Service", show: (account) => <Quiet>{serviceName(account)}</Quiet> },
          {
            title: "Replies by itself",
            show: ({ id }) => {
              const own = places.filter((place) => place.account === id);
              const on = own.filter((place) => place.replies).length;
              return <Quiet>{own.length ? `${on} of ${own.length}` : ""}</Quiet>;
            },
          },
        ]}
        actions={
          <SearchablePicker
            label="Connect an account"
            searchLabel="Search services"
            emptyLabel="No services match"
            align="end"
            value={null}
            options={services
              ?.filter((service) => service.account)
              .map((service) => ({
                value: service.type,
                label: service.name,
                keywords: [service.group],
              }))}
            onPick={(type) => {
              const service = byType.get(type);
              if (service) setEditing({ service });
            }}
            trigger={
              <Button variant="primary" icon={Plus}>
                Connect
              </Button>
            }
          />
        }
        empty={<EmptyState icon={KeyRound} title="No accounts yet" />}
        menu={(account) => (
          <>
            <MenuItem icon={Pencil} label="Change" onSelect={() => change(account)} />
            <MenuItem icon={Trash2} label="Remove" danger onSelect={() => remove(account)} />
          </>
        )}
        end={
          open
            ? {
                id: "account",
                label: open.name,
                width: 380,
                minWidth: 300,
                onClose: () => setOpenId(""),
                content: (
                  <div className="misty-scrollbar-rounded flex h-full flex-col gap-4 overflow-y-auto p-4">
                    <div className="flex items-center gap-3">
                      {openService ? <ServiceIcon service={openService} large /> : null}
                      <Text size="body" weight="medium">
                        {open.name}
                      </Text>
                    </div>
                    {openService ? (
                      <Text size="control" tone="muted" wrap>
                        {openService.description}
                      </Text>
                    ) : null}
                    <div className="flex gap-2">
                      <Button
                        variant="secondary"
                        icon={Pencil}
                        disabled={!openService}
                        onClick={() => change(open)}
                      >
                        Change
                      </Button>
                    </div>
                    <Replies account={open.id} />
                  </div>
                ),
              }
            : undefined
        }
      />
      {dialog}
      {editing ? (
        <AccountDialog
          service={editing.service}
          account={editing.account}
          onDone={setOpenId}
          onClose={() => setEditing(null)}
        />
      ) : null}
    </>
  );
}

/** Where agents may answer by themselves. Everywhere else an answer waits for the person. */
function Replies({ account }: { account: string }) {
  const places = (useList("places").items ?? []).filter((place) => place.account === account);
  if (!places.length) return null;
  return (
    <section aria-label="Reply by itself" className="flex flex-col gap-2">
      <Text size="control">Reply by itself</Text>
      <Text size="meta" tone="muted" wrap>
        Where this is off, an answer waits on the Automations page until you send it.
      </Text>
      {places.map(({ place, name, replies }) => (
        <Field key={place} label={name} layout="inline">
          <Switch
            checked={replies}
            onCheckedChange={(on) =>
              void attempt(() => askHost("place.set", { account, place, replies: on }))
            }
          />
        </Field>
      ))}
    </section>
  );
}
