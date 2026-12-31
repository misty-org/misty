import { useRef, useState, type FormEvent } from "react";
import { Paperclip, X } from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FileInput,
  Input,
  Pressable,
  Textarea,
  notify,
} from "@misty-ui/desktop";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceConversation, SpaceMessage } from "@/features/spaces/api/dto/entities";
import { useSpaceChatDraft } from "@/features/spaces/chat/composer/useSpaceChatDraft";

export function NewForumPostDialog({
  spaceId,
  conversation,
  open,
  onOpenChange,
  canUseModeratedTags,
  canUploadAttachments,
  onCreated,
}: {
  spaceId: string;
  conversation: SpaceConversation;
  open: boolean;
  onOpenChange: (next: boolean) => void;
  canUseModeratedTags: boolean;
  canUploadAttachments: boolean;
  onCreated: (rootId: string, root: SpaceMessage) => void;
}) {
  const [postTitle, setPostTitle] = useState("");
  const [postBody, setPostBody] = useState("");
  const [postTags, setPostTags] = useState<string[]>([]);
  const [creating, setCreating] = useState(false);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const postDraft = useSpaceChatDraft(spaceId, `forum-new:${conversation.id}`, conversation.id);
  const tagRequired = Boolean(
    conversation.forum_require_tag && (conversation.forum_tags?.length ?? 0) > 0,
  );

  const handleCreatePost = async (event: FormEvent) => {
    event.preventDefault();
    const title = postTitle.trim();
    if (!title || creating || postDraft.attachmentUploading) return;
    if (tagRequired && postTags.length === 0) return;
    setCreating(true);
    try {
      const body = postBody.trim();
      const res = await spacesAPI.startThread(spaceId, {
        conversation_id: conversation.id,
        name: title,
        content: body ? [{ type: "text", text: body }] : [{ type: "text", text: title }],
        tag_ids: postTags,
        attachment_ids: postDraft.pendingAttachments.map((att) => att.id),
      });
      onOpenChange(false);
      setPostTitle("");
      setPostBody("");
      setPostTags([]);
      postDraft.reset();
      onCreated(res.thread.root.id, res.thread.root);
    } catch (err) {
      notify({
        message: err instanceof Error ? err.message : "Could not publish post.",
        tone: "error",
      });
    } finally {
      setCreating(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent size="md">
        <form onSubmit={(event) => void handleCreatePost(event)} className="contents">
          <DialogHeader>
            <DialogTitle>{`New post in #${conversation.title}`}</DialogTitle>
          </DialogHeader>
          <DialogBody className="flex flex-col gap-4">
            <Field label="Title">
              <Input
                value={postTitle}
                onChange={(event) => setPostTitle(event.target.value)}
                maxLength={120}
                placeholder="Write a clear title"
                autoFocus
                required
              />
            </Field>
            <Field label="Message">
              <Textarea
                value={postBody}
                onChange={(event) => setPostBody(event.target.value)}
                rows={5}
                placeholder="Share details, context, or links"
              />
            </Field>
            {(conversation.forum_tags ?? []).length > 0 ? (
              <Field label={tagRequired ? "Tags (pick at least one)" : "Tags (optional)"}>
                <div className="flex flex-wrap gap-1.5">
                  {(conversation.forum_tags ?? []).map((tag) => {
                    const blockedTag = Boolean(tag.moderated) && !canUseModeratedTags;
                    const picked = postTags.includes(tag.id);
                    return (
                      <Button
                        key={tag.id}
                        type="button"
                        variant={picked ? "primary" : "secondary"}
                        disabled={blockedTag}
                        onClick={() =>
                          setPostTags((current) =>
                            picked
                              ? current.filter((id) => id !== tag.id)
                              : [...current, tag.id].slice(0, 5),
                          )
                        }
                      >
                        {`${tag.emoji ? `${tag.emoji} ` : ""}${tag.name}`}
                      </Button>
                    );
                  })}
                </div>
              </Field>
            ) : null}
            {canUploadAttachments ? (
              <Field label="Attachments (optional)">
                <div className="flex flex-col gap-2">
                  <FileInput
                    ref={fileInputRef}
                    multiple
                    onChange={(event) => {
                      const picked = Array.from(event.target.files ?? []);
                      event.target.value = "";
                      if (picked.length === 0) return;
                      void postDraft.attachFiles(picked).catch((err) =>
                        notify({
                          message: err instanceof Error ? err.message : "Could not attach files.",
                          tone: "error",
                        }),
                      );
                    }}
                  />
                  <Button
                    type="button"
                    variant="secondary"
                    icon={Paperclip}
                    disabled={postDraft.attachmentUploading || postDraft.attachmentSlotsLeft === 0}
                    onClick={() => fileInputRef.current?.click()}
                  >
                    Attach files or images
                  </Button>
                  {postDraft.pendingAttachments.length > 0 ? (
                    <div className="flex flex-wrap gap-1.5">
                      {postDraft.pendingAttachments.map((att) => (
                        <Badge key={att.id}>
                          <span>{att.display_name}</span>
                          <Pressable
                            onClick={() => postDraft.removeAttachment(att)}
                            aria-label={`Remove ${att.display_name}`}
                            className="ml-1"
                          >
                            <X />
                          </Pressable>
                        </Badge>
                      ))}
                    </div>
                  ) : null}
                </div>
              </Field>
            ) : null}
          </DialogBody>
          <DialogFooter>
            <Button type="button" variant="quiet" onClick={() => onOpenChange(false)}>
              Cancel
            </Button>
            <Button
              type="submit"
              variant="primary"
              disabled={
                !postTitle.trim() ||
                creating ||
                postDraft.attachmentUploading ||
                (tagRequired && postTags.length === 0)
              }
            >
              Publish post
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
