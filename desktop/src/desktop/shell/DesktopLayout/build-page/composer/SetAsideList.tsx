import { useState } from "react";
import { Bookmark, X } from "lucide-react";
import { Button, ComposerStatusRow, IconButton, notify } from "@misty-ui/desktop";
import { errorText } from "@/shared/lib/format";
import { removeAside, type AsideChat, type AsidePrompt } from "./setAside";

const words = ({ text, files }: AsidePrompt) => {
  const names = files.map(({ name }) => name).join(", ");
  const line = text.replace(/\s+/g, " ").trim();
  return line && names ? `${line} (with ${names})` : line || names;
};

/** The messages of this chat that were set aside, over its message box. */
export function SetAsideList({
  chat,
  prompts,
  disabled,
  onBringBack,
}: {
  chat: AsideChat;
  prompts: readonly AsidePrompt[];
  disabled: boolean;
  onBringBack(prompt: AsidePrompt): Promise<void>;
}) {
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  if (!prompts.length) return null;
  const during = (work: Promise<void>) => {
    setBusy(true);
    void work
      .catch((cause: unknown) => notify({ tone: "error", message: errorText(cause) }))
      .finally(() => setBusy(false));
  };
  const remove = async (prompt: AsidePrompt) => {
    const undo = await removeAside(chat, prompt);
    notify({
      message: "Deleted a message you set aside.",
      action: { label: "Undo", onSelect: () => during(undo()) },
    });
  };
  const several = prompts.length > 1;
  return (
    <>
      {several ? (
        <ComposerStatusRow
          icon={Bookmark}
          actions={
            <Button
              size="sm"
              variant="quiet"
              aria-expanded={open}
              onClick={() => setOpen((shown) => !shown)}
            >
              {open ? "Hide" : "Show"}
            </Button>
          }
        >
          {`${prompts.length} messages set aside`}
        </ComposerStatusRow>
      ) : null}
      {several && !open ? null : (
        <div className="flex max-h-40 min-w-0 flex-col overflow-y-auto overscroll-contain">
          {prompts.map((prompt) => (
            <div key={prompt.id} className="shrink-0">
              <ComposerStatusRow
                icon={several ? undefined : Bookmark}
                label={several ? undefined : "Set aside"}
                actions={
                  <>
                    <Button
                      size="sm"
                      variant="quiet"
                      disabled={disabled || busy}
                      onClick={() => during(onBringBack(prompt))}
                    >
                      Bring back
                    </Button>
                    <IconButton
                      label="Delete this message"
                      disabled={busy}
                      onClick={() => during(remove(prompt))}
                    >
                      <X />
                    </IconButton>
                  </>
                }
              >
                {words(prompt)}
              </ComposerStatusRow>
            </div>
          ))}
        </div>
      )}
    </>
  );
}
