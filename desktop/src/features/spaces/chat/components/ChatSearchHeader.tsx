import { useState } from "react";
import { Calendar, X } from "lucide-react";
import {
  Button,
  DateTimeField,
  Field,
  FramedBar,
  IconButton,
  Popover,
  PopoverContent,
  PopoverTrigger,
  Text,
  notify,
} from "@misty-ui/desktop";
import { spacesAPI } from "@/features/spaces/api/api";

function toYmd(ms: number): string {
  const d = new Date(ms);
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

export function ChatSearchHeader({
  spaceId,
  conversationId,
  onJumpToMessage,
  onClose,
}: {
  spaceId: string;
  conversationId: string;
  onJumpToMessage: (messageId: string) => void;
  onClose: () => void;
}) {
  const [dateOpen, setDateOpen] = useState(false);
  const [jumpDate, setJumpDate] = useState<number | null>(null);
  const [jumping, setJumping] = useState(false);

  const handleJumpDate = async () => {
    if (!jumpDate || jumping) return;
    setJumping(true);
    try {
      const res = await spacesAPI.messageByDate(spaceId, conversationId, toYmd(jumpDate));
      if (res.message_id) {
        setDateOpen(false);
        onJumpToMessage(res.message_id);
      } else {
        notify({ message: "No messages found near that date." });
      }
    } catch {
      notify({ message: "Could not jump to that date.", tone: "error" });
    } finally {
      setJumping(false);
    }
  };

  return (
    <FramedBar
      start={
        <Text as="h2" size="control" weight="semibold" tone="bright" className="min-w-0 flex-1">
          Search
        </Text>
      }
    >
      <Popover open={dateOpen} onOpenChange={setDateOpen}>
        <PopoverTrigger asChild>
          <IconButton label="Jump to date" aria-pressed={dateOpen}>
            <Calendar />
          </IconButton>
        </PopoverTrigger>
        <PopoverContent align="end">
          <div className="flex w-64 flex-col gap-3 p-1">
            <Text size="control" weight="semibold" tone="bright">
              Jump to date
            </Text>
            <Field label="Date">
              <DateTimeField dateOnly value={jumpDate} onChange={setJumpDate} />
            </Field>
            <Button
              type="button"
              variant="primary"
              disabled={!jumpDate || jumping}
              onClick={() => void handleJumpDate()}
            >
              Jump
            </Button>
          </div>
        </PopoverContent>
      </Popover>
      <IconButton label="Close search" onClick={onClose}>
        <X />
      </IconButton>
    </FramedBar>
  );
}
