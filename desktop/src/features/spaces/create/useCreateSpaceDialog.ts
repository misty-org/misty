import { shellSwitchSpace } from "@app/shell/shellNavigationPort";
import { reportSystemError } from "@shared/platform/systemErrors";
import { useAppStore } from "@app/shell";
import { spacesAPI } from "@features/spaces/api/api";
import type {
  CreateSpaceRequest,
  CreateSpaceResult,
  SpacePerson,
  SpaceTemplateId,
} from "@features/spaces/api/dto/entities";
import { useEffect, useState, type FormEvent } from "react";
import { useNavigate } from "react-router-dom";
import { restoreDocumentInteractivityAfterModalClose } from "./spacesShellStorage";

const emailPattern = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;

/** The email address in what was typed, or nothing while it isn't one yet. */
export function inviteEmail(typed: string): string {
  const email = typed.trim().toLowerCase();
  return emailPattern.test(email) ? email : "";
}

export function useCreateSpaceDialog(options: {
  createSpace: (input: CreateSpaceRequest) => Promise<CreateSpaceResult>;
  clearError: () => void;
}) {
  const navigate = useNavigate();
  const [open, setOpen] = useState(false);
  const [name, setName] = useState("");
  const [template, setTemplate] = useState<SpaceTemplateId>("");
  const [people, setPeople] = useState<SpacePerson[]>([]);
  const [invites, setInvites] = useState<string[]>([]);
  const [inviteDraft, setInviteDraft] = useState("");
  const [inviteError, setInviteError] = useState("");
  const [creating, setCreating] = useState(false);
  const [createError, setCreateError] = useState("");

  useEffect(() => {
    if (!open) return;
    let active = true;
    void spacesAPI.people().then(
      (result) => {
        if (active) setPeople(result.people);
      },
      () => undefined,
    );
    return () => {
      active = false;
    };
  }, [open]);

  const resetDraft = () => {
    setCreateError("");
    setName("");
    setTemplate("");
    setInvites([]);
    setInviteDraft("");
    setInviteError("");
  };

  const close = () => {
    if (creating) return;
    options.clearError();
    setOpen(false);
    restoreDocumentInteractivityAfterModalClose();
    resetDraft();
  };

  const start = () => {
    options.clearError();
    setOpen(true);
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    const trimmed = name.trim();
    if (!trimmed || creating) return;
    const typed = inviteEmail(inviteDraft);
    if (inviteDraft.trim() && !typed) {
      setInviteError("Enter a whole email address, or clear it.");
      return;
    }
    setCreating(true);
    setCreateError("");
    const pendingInvites = typed && !invites.includes(typed) ? [...invites, typed] : invites;
    let created: CreateSpaceResult;
    try {
      created = await options.createSpace(
        template ? { name: trimmed, template } : { name: trimmed },
      );
    } catch (error) {
      setCreateError(
        error instanceof Error ? error.message : "The Space wasn't created. Try again.",
      );
      reportSystemError({ error, scope: "spaces:create", title: "Space could not be created" });
      setCreating(false);
      return;
    }
    setCreating(false);
    setOpen(false);
    restoreDocumentInteractivityAfterModalClose();
    resetDraft();
    shellSwitchSpace(created.space.id);
    navigate(`/spaces/${encodeURIComponent(created.space.id)}/chat`);
    const sent = await Promise.allSettled(
      pendingInvites.map((email) => spacesAPI.invite(created.space.id, email)),
    );
    const unsent = sent.filter((result) => result.status === "rejected").length;
    if (unsent) {
      useAppStore
        .getState()
        .setMessage(
          `Space created. ${unsent} invitation${unsent === 1 ? "" : "s"} couldn't be made. Invite them from Members.`,
        );
    } else if (pendingInvites.length) {
      useAppStore
        .getState()
        .setMessage(
          "Space created. If they don't get an email, choose New link in Members to share each invitation.",
        );
    }
  };

  return {
    open,
    setOpen,
    name,
    setName: (next: string) => {
      setName(next);
      setCreateError("");
    },
    template,
    setTemplate,
    people,
    invites,
    setInvites,
    inviteDraft,
    setInviteDraft: (next: string) => {
      setInviteDraft(next);
      setInviteError("");
    },
    inviteError,
    creating,
    createError,
    close,
    start,
    submit,
  };
}
