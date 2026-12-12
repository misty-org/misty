import { useEffect, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  ErrorState,
  FieldError,
  PaneLoading,
} from "@misty/ui";
import { useAuth } from "@/features/account";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { spaceAgentsAPI } from "@/features/agents";
import { loadSpaceMembers } from "@/features/spaces/chat/load_space_members";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { useSpaceRoles, useSpaceRolesStore } from "@/features/spaces/roles/use_space_roles";
import {
  ChannelShareAccess,
  noShareAccess,
  shareOverwrites,
  type ShareAccess,
} from "./ChannelShareAccess";

export function shareLine(title: string, privateAgent?: string) {
  const reach = `Everyone who can see ${title} will read its whole history, every thread.`;
  const agent = privateAgent ? ` ${privateAgent} becomes visible to everyone in the Space.` : "";
  return `${reach}${agent} This can't be undone.`;
}

export function ShareChannelDialog(props: {
  spaceId: string;
  conversation: SpaceConversation;
  open: boolean;
  onOpenChange(open: boolean): void;
  onShared(conversation: SpaceConversation): void;
}) {
  const [sharing, setSharing] = useState(false);
  const [error, setError] = useState("");
  const [privateAgent, setPrivateAgent] = useState("");
  const [access, setAccess] = useState<ShareAccess>(noShareAccess);
  const [rolesError, setRolesError] = useState("");
  const { spaceId, open } = props;
  const agentId = props.conversation.agent_id;
  const { user } = useAuth();
  const roles = useSpaceRoles(spaceId);
  const everyone = roles?.find((role) => role.is_default);
  const custom = (roles ?? []).filter((role) => !role.is_default);
  const members = useSpacesStore((state) => state.membersBySpace[spaceId]);
  const loadRoles = () =>
    useSpaceRolesStore
      .getState()
      .load(spaceId)
      .then(() => setRolesError(""))
      .catch((failure: unknown) =>
        setRolesError(failure instanceof Error ? failure.message : String(failure)),
      );
  useEffect(() => {
    if (open) setAccess(noShareAccess);
  }, [open]);
  useEffect(() => {
    if (!open || roles) return;
    void useSpaceRolesStore
      .getState()
      .load(spaceId)
      .catch((failure: unknown) =>
        setRolesError(failure instanceof Error ? failure.message : String(failure)),
      );
  }, [open, roles, spaceId]);
  useEffect(() => {
    if (open && !members) void loadSpaceMembers(spaceId).catch(() => undefined);
  }, [open, members, spaceId]);
  useEffect(() => {
    if (!open || !agentId) return;
    let live = true;
    void spaceAgentsAPI
      .list(spaceId)
      .then((listed) => {
        const agent = listed.agents.find((item) => item.agent_id === agentId);
        if (live) setPrivateAgent(agent?.visibility === "private" ? agent.agent_name : "");
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [open, spaceId, agentId]);
  const share = async () => {
    setSharing(true);
    setError("");
    try {
      const overwrites = everyone ? shareOverwrites(access, everyone.id, user?.id) : [];
      const shared = await spacesAPI.shareWithSpace(
        props.spaceId,
        props.conversation.id,
        overwrites.length ? overwrites : undefined,
      );
      props.onOpenChange(false);
      props.onShared(shared);
    } catch {
      setError("The channel couldn't be shared. Try again.");
    } finally {
      setSharing(false);
    }
  };
  return (
    <Dialog
      open={props.open}
      onOpenChange={(next) => {
        if (sharing) return;
        if (!next) setError("");
        props.onOpenChange(next);
      }}
    >
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>Share this channel with the Space?</DialogTitle>
        </DialogHeader>
        <DialogBody className="grid gap-5">
          <DialogDescription>{shareLine(props.conversation.title, privateAgent)}</DialogDescription>
          {everyone ? (
            <ChannelShareAccess
              everyone={everyone}
              roles={custom}
              members={members}
              me={user?.id}
              access={access}
              disabled={sharing}
              onChange={setAccess}
            />
          ) : roles ? null : rolesError ? (
            <ErrorState
              inline
              title="The channel's access couldn't load"
              line={rolesError}
              action={{ label: "Try again", variant: "secondary", onClick: () => void loadRoles() }}
            />
          ) : (
            <PaneLoading inline label="Loading the channel's access" />
          )}
          <FieldError message={error} />
        </DialogBody>
        <DialogFooter>
          <Button
            variant="quiet"
            type="button"
            disabled={sharing}
            onClick={() => props.onOpenChange(false)}
          >
            Cancel
          </Button>
          <Button
            variant="primary"
            type="button"
            disabled={sharing || !roles}
            onClick={() => void share()}
          >
            Share
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
