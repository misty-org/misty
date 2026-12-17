import { FriendFace } from "./FriendFace";
import { useAccountPresence } from "@/shared/lib/account_presence";
import {
  Button,
  ChoiceGroup,
  DropdownMenu,
  DropdownMenuContent,
  EmptyState,
  FramedBar,
  FramedPage,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuTrigger,
  PersonRow,
  RowGroup,
  SearchField,
  SectionHeading,
  SidewaysScroll,
  notify,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  IconButton,
  Input,
  ListRow,
  Text,
  useConfirmDelete,
} from "@misty/ui";
import {
  Ban,
  Check,
  ListFilter,
  MessageCircle,
  MessageCirclePlus,
  UserPlus,
  UserMinus,
  X,
} from "lucide-react";
import { useState } from "react";
import { socialAPI, type Friend, type Friends } from "./social_api";
import { blockPerson } from "@/features/spaces/members/blocks";
import { AddFriend } from "./AddFriend";
import { blockConsequences } from "./block_consequences";
import { refreshDirectory } from "./social_directory";

export { FriendFace } from "./FriendFace";

type View = "online" | "all" | "requests";

const statusNames = { online: "Online", idle: "Idle", dnd: "Do not disturb", offline: "Offline" };

export function People({
  friends,
  create,
  pending,
}: {
  friends: Friends;
  create: (ids: string[], name: string, confirmed: boolean) => Promise<void>;
  pending: boolean;
}) {
  const { confirm, dialog } = useConfirmDelete();
  const presence = useAccountPresence((state) => state.byUser);
  const custom = useAccountPresence((state) => state.customByUser);
  const [view, setView] = useState<View>(friends.incoming.length ? "requests" : "all");
  const [query, setQuery] = useState("");
  const [compose, setCompose] = useState<"add" | "message" | null>(null);
  const chat = (id: string) => void create([id], "", false);
  const [busy, setBusy] = useState(false);
  const search = query.trim().replace(/^@/, "").toLowerCase();
  const matches = (person: Friend) => person.username.toLowerCase().includes(search);
  const online = friends.friends.filter(
    ({ user_id }) => presence[user_id] && presence[user_id] !== "offline",
  );
  const active = online.filter(({ user_id }) => presence[user_id] === "online");
  const visible = (view === "online" ? online : friends.friends).filter(matches);
  const incoming = friends.incoming.filter(matches);
  const outgoing = friends.outgoing.filter(matches);
  const requests = view === "requests";
  const empty = requests ? !incoming.length && !outgoing.length : !visible.length;
  const views: { value: View; label: string }[] = [
    { value: "online", label: "Online" },
    { value: "all", label: "All" },
    {
      value: "requests",
      label: friends.incoming.length ? "Requests (" + friends.incoming.length + ")" : "Requests",
    },
  ];
  const selectedView = views.find((item) => item.value === view)!.label;

  function switchView(next: View) {
    setView(next);
    setQuery("");
  }

  async function respond(person: Friend, accept: boolean) {
    if (busy) return;
    setBusy(true);
    try {
      await socialAPI.respond(person.user_id, accept);
      await refreshDirectory();
    } catch {
      notify({ message: "Couldn’t update your friends. Try again.", tone: "error" });
    } finally {
      setBusy(false);
    }
  }

  function blockMenu(person: Friend) {
    const block = () => {
      void confirm({
        title: "Block " + person.username + "?",
        what: blockConsequences,
        confirmLabel: "Block",
        onConfirm: async () => {
          await blockPerson(person.user_id);
          await refreshDirectory();
        },
      });
    };
    return <MenuItem icon={Ban} label="Block" danger disabled={busy} onSelect={block} />;
  }

  function requestRows(people: Friend[], received: boolean) {
    if (!people.length) return null;
    return (
      <section>
        <SectionHeading title={received ? "Incoming" : "Sent"} count={people.length} />
        {people.map((person) => (
          <PersonRow
            key={person.user_id}
            face={<FriendFace person={person} />}
            name={person.username}
            menu={received ? blockMenu(person) : undefined}
            line={received ? "Wants to be friends" : "Friend request sent"}
            actions={
              <>
                {received && (
                  <IconButton
                    label={"Accept " + person.username}
                    disabled={busy}
                    onClick={() => void respond(person, true)}
                  >
                    <Check />
                  </IconButton>
                )}
                <IconButton
                  label={(received ? "Decline " : "Cancel request to ") + person.username}
                  disabled={busy}
                  onClick={() => void respond(person, false)}
                >
                  <X />
                </IconButton>
              </>
            }
          />
        ))}
      </section>
    );
  }

  return (
    <>
      {dialog}
      {compose === "message" && friends.friends.length ? (
        <StartGroup
          friends={friends.friends}
          busy={pending}
          close={() => setCompose(null)}
          create={create}
        />
      ) : compose ? (
        <AddFriend
          messaging={compose === "message"}
          close={() => setCompose(null)}
          sent={() => {
            setCompose(null);
            switchView("requests");
          }}
        />
      ) : null}
      <FramedPage
        autoSaveId="friends"
        toolbar={
          <FramedBar
            className="@container"
            start={
              <>
                <Text size="page" weight="semibold" className="shrink-0">
                  Friends
                </Text>
                <div className="min-w-0 @xl:hidden">
                  <DropdownMenu>
                    <MenuTrigger
                      label={"Friends view, " + selectedView}
                      value={
                        <>
                          <ListFilter className="@xs:hidden" aria-hidden />
                          <span className="hidden @xs:inline">{selectedView}</span>
                        </>
                      }
                      className="max-w-full gap-1"
                    />
                    <DropdownMenuContent align="start">
                      <MenuRadioGroup
                        value={view}
                        onValueChange={(value) => switchView(value as View)}
                      >
                        {views.map((option) => (
                          <MenuRadioItem key={option.value} {...option} />
                        ))}
                      </MenuRadioGroup>
                    </DropdownMenuContent>
                  </DropdownMenu>
                </div>
                <SidewaysScroll fade className="hidden @xl:flex">
                  <ChoiceGroup<View>
                    label="Friends view"
                    track="bare"
                    value={view}
                    onChange={switchView}
                    options={views}
                  />
                </SidewaysScroll>
                <div className="hidden shrink-0 @md:block">
                  <Button variant="primary" onClick={() => setCompose("add")}>
                    Add friend
                  </Button>
                </div>
              </>
            }
          >
            <div className="@md:hidden">
              <IconButton label="Add friend" variant="primary" onClick={() => setCompose("add")}>
                <UserPlus />
              </IconButton>
            </div>
            <IconButton
              label="Start message"
              disabled={pending}
              onClick={() => setCompose("message")}
            >
              <MessageCirclePlus />
            </IconButton>
          </FramedBar>
        }
        end={{
          id: "active",
          label: "Resize active friends",
          width: 288,
          minWidth: 224,
          maxWidth: 400,
          touch: "hide",
          content: (
            <aside
              className="flex h-full flex-col gap-3 overflow-y-auto p-4"
              aria-label="Active now"
            >
              <Text size="title" weight="semibold">
                Active now
              </Text>
              {active.length ? (
                active.map((person) => (
                  <RowGroup key={person.user_id}>
                    <PersonRow
                      face={<FriendFace person={person} />}
                      name={person.username}
                      line={custom[person.user_id] || statusNames.online}
                      onOpen={pending ? undefined : () => chat(person.user_id)}
                    />
                  </RowGroup>
                ))
              ) : (
                <Text tone="muted" wrap>
                  No friends active right now.
                </Text>
              )}
            </aside>
          ),
        }}
      >
        <div className="flex h-full min-h-0 flex-col gap-4 px-4 pt-3">
          <SearchField
            framed
            findScope="page"
            aria-label={requests ? "Search requests" : "Search friends"}
            placeholder={requests ? "Search requests" : "Search friends"}
            value={query}
            onChange={(event) => setQuery(event.target.value)}
          />
          {empty ? (
            <EmptyState
              title={
                search
                  ? "No matches"
                  : requests
                    ? "No pending requests"
                    : friends.friends.length
                      ? "No friends online"
                      : "Add your first friend"
              }
              action={
                search
                  ? { label: "Clear search", onClick: () => setQuery("") }
                  : requests
                    ? undefined
                    : friends.friends.length
                      ? { label: "View all friends", onClick: () => switchView("all") }
                      : { label: "Add friend", onClick: () => setCompose("add") }
              }
            />
          ) : (
            <div key={view} className="min-h-0 flex-1 space-y-4 overflow-y-auto pb-4">
              {requests ? (
                <>
                  {requestRows(incoming, true)}
                  {requestRows(outgoing, false)}
                </>
              ) : (
                <section>
                  <SectionHeading
                    title={view === "online" ? "Online" : "All friends"}
                    count={visible.length}
                  />
                  {visible.map((person) => {
                    const status = presence[person.user_id] ?? "offline";
                    const message = () => chat(person.user_id);
                    return (
                      <PersonRow
                        key={person.user_id}
                        face={<FriendFace person={person} />}
                        name={person.username}
                        line={custom[person.user_id] || statusNames[status]}
                        away={status === "offline"}
                        onOpen={pending ? undefined : message}
                        actions={
                          <IconButton
                            label={"Message " + person.username}
                            disabled={pending}
                            onClick={message}
                          >
                            <MessageCircle />
                          </IconButton>
                        }
                        menu={
                          <>
                            <MenuItem
                              icon={UserMinus}
                              label="Remove friend"
                              danger
                              disabled={busy}
                              onSelect={() =>
                                confirm({
                                  title: "Remove " + person.username + " from friends?",
                                  what: "You can send a new friend request later.",
                                  confirmLabel: "Remove",
                                  onConfirm: () => respond(person, false),
                                })
                              }
                            />
                            {blockMenu(person)}
                          </>
                        }
                      />
                    );
                  })}
                </section>
              )}
            </div>
          )}
        </div>
      </FramedPage>
    </>
  );
}

export function StartGroup({
  friends,
  busy,
  close,
  create,
}: {
  friends: Friend[];
  busy: boolean;
  close: () => void;
  create: (ids: string[], name: string, confirmed: boolean) => Promise<void>;
}) {
  const [selected, setSelected] = useState<string[]>([]);
  const [title, setTitle] = useState("");
  const [query, setQuery] = useState("");
  const ids = selected.filter((id) => friends.some((friend) => friend.user_id === id));
  const search = query.trim().replace(/^@/, "").toLowerCase();
  const visible = friends.filter((friend) => friend.username.toLowerCase().includes(search));
  const group = ids.length > 1;
  const full = ids.length >= 23;
  return (
    <Dialog
      open
      onOpenChange={(v) => {
        if (!v && !busy) close();
      }}
    >
      <DialogContent layout="scroll" size="sm">
        <DialogHeader>
          <DialogTitle>{group ? "New group" : "New message"}</DialogTitle>
          <DialogDescription>
            {group
              ? "New members see the full history, files and reactions. Private Library links need permission."
              : "Choose one friend, or several to make a group."}
          </DialogDescription>
        </DialogHeader>
        <DialogBody className="grid auto-rows-max gap-2">
          <SearchField
            aria-label="Search recipients"
            placeholder="Search friends"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            disabled={busy}
          />
          {group && (
            <Input
              aria-label="Group name"
              placeholder="Group name"
              value={title}
              disabled={busy}
              onChange={(e) => setTitle(e.target.value)}
            />
          )}
          {ids.length > 0 && (
            <Text role="status" size="meta" tone="muted" wrap>
              {full
                ? "Group limit reached. Remove someone to add another friend."
                : `${ids.length} selected`}{" "}
              {friends
                .filter((person) => ids.includes(person.user_id))
                .map((person) => person.username)
                .join(", ")}
            </Text>
          )}
          {!visible.length && <Text tone="muted">No matching friends</Text>}
          {visible.length > 0 && (
            <RowGroup>
              {visible.map((person) => {
                const picked = ids.includes(person.user_id);
                return (
                  <ListRow
                    key={person.user_id}
                    leading={<FriendFace person={person} size="sm" />}
                    label={person.username}
                    checked={picked}
                    disabled={busy || (!picked && full)}
                    onOpen={() =>
                      setSelected(
                        picked
                          ? ids.filter((id) => id !== person.user_id)
                          : [...ids, person.user_id],
                      )
                    }
                  />
                );
              })}
            </RowGroup>
          )}
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={close} disabled={busy}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={busy || !ids.length}
            onClick={() => void create(ids, group ? title : "", group)}
          >
            {group ? "Create group" : "Message"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
