import { AgentTurn, MessageTools, SecretField, ShortcutField, Text } from "@misty-ui/desktop";
import { Copy, Pencil, RotateCcw, ThumbsUp, Trash2 } from "lucide-react";
import { useState } from "react";
import { GalleryRow, GallerySection } from "./GalleryLayout";

const wait = (ms: number) => new Promise<void>((resolve) => window.setTimeout(resolve, ms));

function SecretFieldSamples() {
  const [saved, setSaved] = useState(false);
  return (
    <>
      <GalleryRow label="SecretField">
        <SecretField
          label="OpenAI key"
          className="w-60"
          saved={saved}
          onSave={async () => {
            await wait(600);
            setSaved(true);
          }}
          onRemove={async () => {
            await wait(600);
            setSaved(false);
          }}
        />
      </GalleryRow>
      <GalleryRow label="SecretField states">
        <SecretField
          label="Search key"
          className="w-60"
          saved={null}
          onSave={() => {}}
          onRemove={() => {}}
        />
        <SecretField
          label="Access token"
          className="w-60"
          saved={false}
          error="That key was refused. Check it and paste it again."
          onSave={() => {}}
          onRemove={() => {}}
        />
      </GalleryRow>
    </>
  );
}

function ShortcutFieldSamples() {
  const [newChat, setNewChat] = useState<string | null>("Cmd+N");
  const [search, setSearch] = useState<string | null>(null);
  const conflict = search && search === newChat ? "Already used by New chat" : undefined;
  return (
    <GalleryRow label="ShortcutField">
      <ShortcutField label="New chat" className="w-48" value={newChat} onChange={setNewChat} />
      <ShortcutField
        label="Search"
        className="w-48"
        value={search}
        conflict={conflict}
        onChange={setSearch}
      />
    </GalleryRow>
  );
}

const noop = () => undefined;
const now = "2026-12-28T14:14:00Z";

function MessageSamples() {
  const [rating, setRating] = useState(false);
  return (
    <GalleryRow label="AgentTurn and MessageTools, on hover">
      <div className="grid w-140 grid-cols-1">
        <AgentTurn
          variant="prompt"
          outgoing
          name="You"
          time="2:14 PM"
          dateTime={now}
          tools={
            <MessageTools
              tools={[
                { id: "edit", icon: Pencil, label: "Edit message", quick: true, onSelect: noop },
                { id: "copy", icon: Copy, label: "Copy text", quick: true, onSelect: noop },
                { id: "again", icon: RotateCcw, label: "Ask again", onSelect: noop },
              ]}
            />
          }
        >
          <Text size="body">A message from the person; hover it.</Text>
        </AgentTurn>
        <AgentTurn
          name="Misty"
          time="2:15 PM"
          dateTime={now}
          tools={
            <MessageTools
              tools={[
                { id: "copy", icon: Copy, label: "Copy text", quick: true, onSelect: noop },
                {
                  id: "good",
                  icon: ThumbsUp,
                  label: "Good response",
                  quick: true,
                  pressed: rating,
                  onSelect: () => setRating((given) => !given),
                },
                { id: "delete", icon: Trash2, label: "Delete", danger: true, onSelect: noop },
              ]}
            />
          }
        >
          <Text size="body">A reply. Its time and its tools show while it is hovered.</Text>
        </AgentTurn>
      </div>
    </GalleryRow>
  );
}

export function PatternsSection() {
  return (
    <GallerySection title="Secrets, shortcuts and message actions">
      <SecretFieldSamples />
      <ShortcutFieldSamples />
      <MessageSamples />
    </GallerySection>
  );
}
