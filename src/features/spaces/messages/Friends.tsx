import { ChatAvatar } from "@/features/spaces/chat/components/ChatAvatar";
import { useMemberPicture } from "@/features/spaces/members/member_pictures";
import { useAccountPresence } from "@/shared/lib/account_presence";
import {
  Button,
  ChoiceGroup,
  EmptyState,
  FramedBar,
  FramedPage,
  MenuItem,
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
  PresenceFace,
  Text,
  useConfirmDelete,
} from "@misty/ui";
import { Ban, Check, MessageCircle, MessageCirclePlus, UserPlus, UserMinus, X } from "lucide-react";
import { useState } from "react";
import { socialAPI, type Friend, type Friends } from "./social_api";
import { blockPerson } from "@/features/spaces/members/blocks";
import { AddFriend } from "./AddFriend";
import { blockConsequences } from "./block_consequences";
import { refreshDirectory } from "./social_directory";

export function FriendFace({
  person,
  size = "default",
}: {
  person: Friend;
  size?: "default" | "lg" | "sm" | "xs";
}) {
  const url = useMemberPicture(person.user_id, person.avatar_version);
  const presence = useAccountPresence((state) => state.byUser[person.user_id]);
  const face = (
    <ChatAvatar id={person.user_id} name={person.username} src={url ?? undefined} size={size} />
  );
  return presence ? (
    <PresenceFace face={size} presence={presence}>
      {face}
    </PresenceFace>
  ) : (
    face
  );
}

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
                <SidewaysScroll fade>
                  <ChoiceGroup<View>
                    label="Friends view"
                    track="bare"
                    value={view}
                    onChange={switchView}
                    options={[
                      { value: "online", label: "Online" },
                      { value: "all", label: "All" },
                      {
                        value: "requests",
                        label: friends.incoming.length
                          ? "Requests (" + friends.incoming.length + ")"
                          : "Requests",
                      },
                    ]}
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
              aria-label="Active Now"
            >
              <Text size="title" weight="semibold">
                Active Now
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
  const [ids, setIds] = useState<string[]>([]);
  const [title, setTitle] = useState("");
  const group = ids.length > 1;
  return (
    <Dialog
      open
      onOpenChange={(v) => {
        if (!v && !busy) close();
      }}
    >
      <DialogContent layout="scroll" size="sm">
        <DialogHeader>
          <DialogTitle>New conversation</DialogTitle>
          <DialogDescription>
            {group
              ? "Everyone you add now or later can see the full history, including files and reactions. Private Library links still need permission."
              : "Choose one friend, or several to make a group."}
          </DialogDescription>
        </DialogHeader>
        <DialogBody>
          {group && (
            <Input
              aria-label="Group name"
              placeholder="Group name"
              value={title}
              onChange={(e) => setTitle(e.target.value)}
            />
          )}
          {friends.map((person) => (
            <ListRow
              key={person.user_id}
              leading={<FriendFace person={person} />}
              label={person.username}
              trailing={ids.includes(person.user_id) ? <Check aria-label="Selected" /> : null}
              onOpen={() =>
                setIds((prev) =>
                  prev.includes(person.user_id)
                    ? prev.filter((id) => id !== person.user_id)
                    : [...prev, person.user_id],
                )
              }
            />
          ))}
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={close}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={busy || !ids.length || ids.length > 23}
            onClick={() => void create(ids, title, group)}
          >
            {group ? "Create group" : "Message"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
