import { useState } from "react";
import { Plus, Users } from "lucide-react";
import {
  CountMark,
  IconButton,
  NavGroupHeading,
  NavRow,
  NavRowLabel,
  RowTools,
  spaceIcons,
  notify,
} from "@misty/ui";
import { useAuth } from "@/features/account";
import { spaceWindow, type WorkspaceView } from "@/features/app-windows";
import {
  FriendFace,
  StartGroup,
  directName,
  socialAPI,
  useAccountDirectory,
  refreshDirectory,
  useDirectory,
} from "@/features/spaces/messages";
import { SidebarRow } from "./SidebarRow";
import { openSidebarRoute } from "./space_navigation";
import { chatSectionClass, faceSlotClass, sidebarMarkSlotClass } from "./styles";

type Props = { route: string; onOpen(view: WorkspaceView): void };

export function PersonalPlaces({
  route,
  onOpen,
  personalSpace,
}: Props & { personalSpace?: boolean }) {
  const { user } = useAuth();
  const { friends } = useAccountDirectory(user?.id ?? "");
  const path = route.split(/[?#]/)[0];
  const here = path === "/home/friends" || path === "/home";
  return (
    <>
      {!personalSpace && (
        <SidebarRow
          label="Library"
          icon={<spaceIcons.artifacts />}
          current={path === "/home/library"}
          onOpen={(event) => openSidebarRoute("/home/library", onOpen, event)}
        />
      )}
      <NavRow
        current={here}
        className="gap-2.5 font-medium"
        onClick={(event) => openSidebarRoute("/home/friends", onOpen, event)}
      >
        <span className={sidebarMarkSlotClass}>
          <Users aria-hidden="true" />
        </span>
        <NavRowLabel bright={here} className="flex-1">
          Friends
        </NavRowLabel>
        <CountMark count={friends?.incoming.length ?? 0} label="Friend requests" />
      </NavRow>
      <SidebarRow
        label="Agents"
        icon={<spaceIcons.agents />}
        current={path === "/home/agents"}
        onOpen={(event) => openSidebarRoute("/home/agents", onOpen, event)}
      />
    </>
  );
}

export function PersonalMessages({ route, onOpen }: Props) {
  const { user } = useAuth();
  const me = user?.id ?? "";
  const { friends, conversations, owner } = useAccountDirectory(me);
  const [expanded, setExpanded] = useState(true);
  const [creating, setCreating] = useState(false);
  const [busy, setBusy] = useState(false);
  const open = (path: string, event?: React.MouseEvent) => openSidebarRoute(path, onOpen, event);
  const chatPath = (id: string) => "/home/messages/" + encodeURIComponent(id);
  async function create(ids: string[], title: string, confirmed: boolean) {
    if (busy) return;
    const side = spaceWindow().key;
    setBusy(true);
    try {
      const dm = await socialAPI.create(ids, title, confirmed);
      await refreshDirectory();
      if (side !== spaceWindow().key || owner !== useDirectory.getState().owner) return;
      setCreating(false);
      setExpanded(true);
      open(chatPath(dm.id));
    } catch {
      notify({ message: "Couldn’t start this conversation. Try again.", tone: "error" });
    } finally {
      setBusy(false);
    }
  }
  return (
    <section className={chatSectionClass} aria-label="Direct messages">
      <NavGroupHeading
        name="Direct Messages"
        className="group/row"
        collapsible={{ open: expanded, onToggle: () => setExpanded((v) => !v) }}
      >
        <RowTools>
          <IconButton
            label="New message"
            onClick={(event) =>
              friends?.friends.length ? setCreating(true) : open("/home/friends", event)
            }
          >
            <Plus />
          </IconButton>
        </RowTools>
      </NavGroupHeading>
      {expanded &&
        conversations?.map((dm) => {
          const path = chatPath(dm.id);
          const here = route.split(/[?#]/)[0] === path;
          const peer = dm.kind === "direct" && dm.members.find((p) => p.user_id !== me);
          const unread = Math.max(0, dm.last_seq - dm.read_seq);
          return (
            <NavRow
              key={dm.id}
              face
              current={here}
              className="gap-2.5"
              onClick={(event) => open(path, event)}
            >
              {peer ? (
                <span className={faceSlotClass}>
                  <FriendFace person={peer} size="xs" />
                </span>
              ) : (
                <span className={sidebarMarkSlotClass}>
                  <Users />
                </span>
              )}
              <NavRowLabel bright={unread > 0 || here} className="min-w-0 flex-1">
                {directName(dm, me)}
              </NavRowLabel>
              <CountMark count={unread} label={unread + " unread"} />
            </NavRow>
          );
        })}
      {creating && friends && (
        <StartGroup
          key={owner}
          friends={friends.friends}
          busy={busy}
          close={() => setCreating(false)}
          create={create}
        />
      )}
    </section>
  );
}
