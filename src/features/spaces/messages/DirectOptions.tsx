import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  ListRow,
  Text,
  useConfirmDelete,
} from "@misty/ui";
import { PersonalFiles } from "@/features/spaces/artifacts/MyLibrary";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { blockPerson } from "@/features/spaces/members/blocks";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { directName, socialAPI, type Direct, type Friend } from "./social_api";
import { refreshDirectory } from "./social_directory";
import { blockConsequences } from "./block_consequences";

export function PickAttachment({
  close,
  pick,
}: {
  close: () => void;
  pick: (item: Artifact) => void;
}) {
  return (
    <Dialog
      open
      onOpenChange={(v) => {
        if (!v) close();
      }}
    >
      <DialogContent size="sm" layout="scroll">
        <DialogHeader>
          <DialogTitle>Attach a copy</DialogTitle>
          <DialogDescription>
            The file stays in My Library. Sending shares this version with the conversation.
          </DialogDescription>
        </DialogHeader>
        <DialogBody>
          <PersonalFiles pick={pick} />
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={close}>
            Cancel
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function ConversationMembers({
  dm,
  friends,
  me,
  close,
  leave,
}: {
  dm: Direct;
  friends: Friend[];
  me: string;
  close: () => void;
  leave: () => void;
}) {
  const { confirm, dialog } = useConfirmDelete();
  const name = directName(dm, me);
  const others = friends.filter((f) => !dm.members.some((m) => m.user_id === f.user_id));
  async function ask(
    title: string,
    what: string,
    label: string,
    action: () => Promise<unknown>,
    leaving = false,
  ) {
    const ok = await confirm({
      title,
      what,
      confirmLabel: label,
      onConfirm: async () => {
        await action();
      },
    });
    if (ok) {
      close();
      if (leaving) leave();
      void refreshDirectory();
    }
  }
  return (
    <>
      <Dialog
        open
        onOpenChange={(v) => {
          if (!v) close();
        }}
      >
        <DialogContent layout="scroll" size="sm">
          <DialogHeader>
            <DialogTitle>{name}</DialogTitle>
            <DialogDescription>
              {dm.kind === "group"
                ? "New people can read the entire history, including files and reactions."
                : "A private conversation across Spaces."}
            </DialogDescription>
          </DialogHeader>
          <DialogBody>
            <div className="flex flex-col gap-2">
              {dm.members.map((p) => (
                <ListRow
                  key={p.user_id}
                  label={p.username}
                  trailing={
                    p.user_id !== me ? (
                      <Button
                        variant="quiet"
                        onClick={() =>
                          void ask(
                            "Block " + p.username + "?",
                            blockConsequences,
                            "Block",
                            () => blockPerson(p.user_id),
                            true,
                          )
                        }
                      >
                        Block
                      </Button>
                    ) : undefined
                  }
                />
              ))}
              {dm.kind === "group" && others.length > 0 && (
                <>
                  <Text weight="semibold">Add a friend</Text>
                  {others.map((p) => (
                    <ListRow
                      key={p.user_id}
                      label={p.username}
                      onOpen={() =>
                        void ask(
                          "Add " + p.username + "?",
                          "They’ll see every earlier message, reaction and attachment. A private Library link still requires its own permission.",
                          "Add and share history",
                          () => socialAPI.add(dm.id, p.user_id, true),
                        )
                      }
                    />
                  ))}
                </>
              )}
              {dm.agents?.length ? (
                <>
                  <Text weight="semibold">Linked agents</Text>
                  {dm.agents.map((a) => (
                    <ListRow
                      key={a.publication_id}
                      label={a.name}
                      description={"Joined after message " + a.join_seq + ". No earlier context."}
                    />
                  ))}
                  <Button
                    variant="quiet"
                    onClick={() => {
                      close();
                      requestOpenRoute("/home/agents", true);
                    }}
                  >
                    Open agents in Workbench
                  </Button>
                </>
              ) : null}
            </div>
          </DialogBody>
          <DialogFooter>
            {dm.kind === "group" && (
              <Button
                variant="quiet"
                onClick={() =>
                  void ask(
                    "Leave this group?",
                    "The other members keep the conversation. You’ll lose access to its messages and files.",
                    "Leave group",
                    () => socialAPI.leave(dm.id),
                    true,
                  )
                }
              >
                Leave group
              </Button>
            )}
            <Button onClick={close}>Done</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      {dialog}
    </>
  );
}
