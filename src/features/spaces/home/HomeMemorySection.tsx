import { useMemo, useState } from "react";
import { Trash2 } from "lucide-react";
import {
  Button,
  IconButton,
  Input,
  ListRow,
  OptionSelect,
  RowTools,
  SettingsRow,
  SettingsSection,
  Text,
  Textarea,
  notify,
} from "@misty/ui";
import { dayLabel, memoryCategoryOptions } from "./home_options";
import { orchestratorAPI, type SpaceCoreMemory } from "./home_api";

export function CoreMemorySection({
  spaceId,
  memories,
  onMemoriesChanged,
}: {
  spaceId: string;
  memories: SpaceCoreMemory[];
  onMemoriesChanged: () => void;
}) {
  const [title, setTitle] = useState("");
  const [content, setContent] = useState("");
  const [category, setCategory] = useState("general");
  const [adding, setAdding] = useState(false);

  const memoriesByDay = useMemo(() => {
    const groups = new Map<string, SpaceCoreMemory[]>();
    for (const memory of memories) {
      const label = dayLabel(memory.created_at);
      const list = groups.get(label) ?? [];
      list.push(memory);
      groups.set(label, list);
    }
    return Array.from(groups.entries());
  }, [memories]);

  const add = async () => {
    const nextTitle = title.trim();
    const nextContent = content.trim();
    if (!nextTitle || !nextContent) return;
    setAdding(true);
    try {
      await orchestratorAPI.createMemory(spaceId, {
        title: nextTitle,
        content: nextContent,
        category,
      });
      setTitle("");
      setContent("");
      onMemoriesChanged();
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not add memory",
        tone: "error",
      });
    } finally {
      setAdding(false);
    }
  };

  const remove = async (memoryId: string) => {
    try {
      await orchestratorAPI.deleteMemory(spaceId, memoryId);
      onMemoriesChanged();
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not delete memory",
        tone: "error",
      });
    }
  };

  return (
    <>
      <SettingsSection title="Add memory">
        <SettingsRow label="Title" stacked>
          <Input
            aria-label="Memory title"
            placeholder="Short title"
            value={title}
            onChange={(event) => setTitle(event.target.value)}
          />
        </SettingsRow>
        <SettingsRow label="Category" stacked>
          <OptionSelect
            aria-label="Memory category"
            value={category}
            options={memoryCategoryOptions}
            onValueChange={setCategory}
          />
        </SettingsRow>
        <SettingsRow label="Note" stacked>
          <Textarea
            aria-label="Memory content"
            rows={3}
            placeholder="What should Core remember?"
            value={content}
            onChange={(event) => setContent(event.target.value)}
          />
        </SettingsRow>
        <div className="flex justify-end px-3 pb-3">
          <Button
            variant="primary"
            size="md"
            disabled={adding || !title.trim() || !content.trim()}
            onClick={() => void add()}
          >
            Add
          </Button>
        </div>
      </SettingsSection>

      <SettingsSection title="Memories">
        {memoriesByDay.length === 0 ? (
          <div className="px-3 py-2">
            <Text size="meta" tone="muted">
              No memories yet.
            </Text>
          </div>
        ) : (
          memoriesByDay.map(([day, items]) => (
            <div key={day} className="flex flex-col gap-1 px-3 py-2">
              <Text size="caption" tone="muted">
                {day}
              </Text>
              {items.map((memory) => (
                <ListRow
                  key={memory.id}
                  label={memory.title}
                  description={`${memory.category}, ${memory.created_by_name || "teammate"}`}
                  trailing={
                    <RowTools reveal="hover">
                      <IconButton
                        label="Delete memory"
                        variant="quiet"
                        onClick={() => void remove(memory.id)}
                      >
                        <Trash2 aria-hidden="true" />
                      </IconButton>
                    </RowTools>
                  }
                />
              ))}
            </div>
          ))
        )}
      </SettingsSection>
    </>
  );
}
