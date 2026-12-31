import { useRef } from "react";
import { Camera, Trash2 } from "lucide-react";
import {
  Button,
  ConfirmDeleteDialog,
  FileInput,
  Input,
  notify,
  PersonProfileSection,
  Textarea,
} from "@misty-ui/desktop";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceMember } from "@/features/spaces/api/dto/entities";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import {
  BanMemberDialog,
  TimeoutMemberDialog,
} from "@/features/spaces/moderation/ModerationDialogs";
import { ReportDialog } from "@/features/spaces/moderation/ReportDialog";

export function PersonSpaceProfileSections(props: {
  spaceId: string;
  isMe: boolean;
  member?: SpaceMember;
  displayName: string;
  spaceNickname: string;
  setSpaceNickname(next: string): void;
  saveSpaceNickname(): Promise<void>;
  uploadingSpaceAvatar: boolean;
  handleSpaceAvatarFile(file: File | undefined): Promise<void>;
  privateNote: string;
  setPrivateNote(next: string): void;
  savePrivateNote(): Promise<void>;
}) {
  const spaceAvatarInputRef = useRef<HTMLInputElement>(null);
  return (
    <>
      {props.isMe && props.member ? (
        <PersonProfileSection title="Profile in this Space">
          <div className="flex flex-col gap-2">
            <Input
              aria-label="Space name"
              placeholder={`Space nickname (${props.member.display_name || props.member.username || props.member.name})`}
              maxLength={64}
              value={props.spaceNickname}
              onChange={(event) => props.setSpaceNickname(event.target.value)}
              onBlur={() => void props.saveSpaceNickname()}
            />
            <div className="flex items-center gap-1.5">
              <FileInput
                ref={spaceAvatarInputRef}
                accept="image/*"
                onChange={(event) => {
                  const file = event.target.files?.[0];
                  event.target.value = "";
                  void props.handleSpaceAvatarFile(file);
                }}
              />
              <Button
                type="button"
                variant="secondary"
                size="sm"
                icon={Camera}
                disabled={props.uploadingSpaceAvatar}
                onClick={() => spaceAvatarInputRef.current?.click()}
              >
                Space picture
              </Button>
              {props.member.space_avatar_version ? (
                <Button
                  type="button"
                  variant="quiet"
                  size="sm"
                  icon={Trash2}
                  disabled={props.uploadingSpaceAvatar}
                  onClick={() =>
                    void spacesAPI
                      .removeSpaceMemberAvatar(props.spaceId)
                      .then(() => useSpacesStore.getState().loadMembers(props.spaceId))
                      .then(() => notify({ message: "Reverted to account picture." }))
                      .catch(() =>
                        notify({ message: "Could not remove Space picture.", tone: "error" }),
                      )
                  }
                >
                  Use default
                </Button>
              ) : null}
            </div>
          </div>
        </PersonProfileSection>
      ) : null}
      {!props.isMe ? (
        <PersonProfileSection title="Private note">
          <Textarea
            aria-label={`Private note about ${props.displayName}`}
            rows={2}
            maxLength={500}
            placeholder="Add a note only you can see…"
            value={props.privateNote}
            onChange={(event) => props.setPrivateNote(event.target.value)}
            onBlur={() => void props.savePrivateNote()}
          />
        </PersonProfileSection>
      ) : null}
    </>
  );
}

export function ChatPersonProfileDialogs(props: {
  spaceId: string;
  userId: string;
  displayName: string;
  confirmBlock: boolean;
  setConfirmBlock(next: boolean): void;
  runBlock(): Promise<void>;
  reportOpen: boolean;
  setReportOpen(next: boolean): void;
  banOpen: boolean;
  setBanOpen(next: boolean): void;
  timeoutOpen: boolean;
  setTimeoutOpen(next: boolean): void;
  onClose?: () => void;
}) {
  return (
    <>
      <ConfirmDeleteDialog
        open={props.confirmBlock}
        onOpenChange={props.setConfirmBlock}
        title={`Block ${props.displayName}?`}
        what="They won't be able to message you directly, and their messages will be hidden. You can unblock them anytime."
        confirmLabel="Block"
        onConfirm={props.runBlock}
      />
      {props.reportOpen ? (
        <ReportDialog
          spaceId={props.spaceId}
          userId={props.userId}
          subjectLabel={props.displayName}
          open={props.reportOpen}
          onOpenChange={props.setReportOpen}
        />
      ) : null}
      {props.banOpen ? (
        <BanMemberDialog
          spaceId={props.spaceId}
          userId={props.userId}
          memberName={props.displayName}
          open={props.banOpen}
          onOpenChange={props.setBanOpen}
          onDone={props.onClose}
        />
      ) : null}
      {props.timeoutOpen ? (
        <TimeoutMemberDialog
          spaceId={props.spaceId}
          userId={props.userId}
          memberName={props.displayName}
          open={props.timeoutOpen}
          onOpenChange={props.setTimeoutOpen}
        />
      ) : null}
    </>
  );
}

export async function convertImageToSquarePng(file: File): Promise<Blob> {
  const url = URL.createObjectURL(file);
  try {
    const img = await new Promise<HTMLImageElement>((resolve, reject) => {
      const el = new Image();
      el.onload = () => resolve(el);
      el.onerror = () => reject(new Error("Could not read image."));
      el.src = url;
    });
    const side = Math.min(256, Math.max(64, Math.min(img.naturalWidth, img.naturalHeight)));
    const canvas = document.createElement("canvas");
    canvas.width = side;
    canvas.height = side;
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("Canvas unavailable.");
    const minDim = Math.min(img.naturalWidth, img.naturalHeight);
    const sx = (img.naturalWidth - minDim) / 2;
    const sy = (img.naturalHeight - minDim) / 2;
    ctx.drawImage(img, sx, sy, minDim, minDim, 0, 0, side, side);
    return await new Promise<Blob>((resolve, reject) => {
      canvas.toBlob(
        (blob) => (blob ? resolve(blob) : reject(new Error("Could not encode PNG."))),
        "image/png",
      );
    });
  } finally {
    URL.revokeObjectURL(url);
  }
}
