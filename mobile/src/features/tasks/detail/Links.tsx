import { linkHost, linkHref } from "@misty/core/tasks/taskLinks";
import type { SpaceTask, TaskLink } from "@misty/core/tasks/taskTypes";
import {
  ActionSheet,
  ConfirmSheet,
  Field,
  GroupRow,
  IconButton,
  Notice,
  RowGroup,
  SectionHeading,
} from "@misty-ui/mobile";
import * as Clipboard from "expo-clipboard";
import { Copy, Ellipsis, Link2, Trash2 } from "lucide-react-native";
import { useState } from "react";
import { Linking, View } from "react-native";
import { useDoing } from "@/state/asked";
import { useTasks } from "@/state/taskStore";
import { phoneWord } from "@/app/shell/thisPhone";

/** Pages that belong to a task. */
export function Links({ task, links }: { task: SpaceTask; links: TaskLink[] }) {
  const [held, setHeld] = useState<{ link: TaskLink; open: boolean }>();
  const { problem, setProblem, run } = useDoing();
  if (!links.length) return null;
  const open = (url: string) =>
    void Linking.openURL(url).catch(() =>
      setProblem(`Nothing on this ${phoneWord} opens that link.`),
    );
  return (
    <View className="pt-2">
      <SectionHeading title="Links" count={links.length} />
      <RowGroup>
        {links.map((link) => {
          const name = link.title || linkHost(link.url);
          return (
            <GroupRow
              key={link.id}
              icon={Link2}
              label={name}
              lines={1}
              line={link.title ? linkHost(link.url) : undefined}
              acts
              onPress={() => open(link.url)}
              end={
                <IconButton
                  label={`More for ${name}`}
                  icon={Ellipsis}
                  onPress={() => setHeld({ link, open: true })}
                />
              }
            />
          );
        })}
      </RowGroup>
      {problem ? <Notice tone="error" message={problem} className="mx-3 mt-2" /> : null}
      <ActionSheet
        open={Boolean(held?.open)}
        onClose={() => setHeld((now) => now && { ...now, open: false })}
        label={held?.link.title || "Link"}
        rows={
          held
            ? [
                {
                  label: "Copy link",
                  icon: Copy,
                  onPress: () => void Clipboard.setStringAsync(held.link.url),
                },
                {
                  label: "Remove",
                  icon: Trash2,
                  danger: true,
                  onPress: () =>
                    void run("remove", () =>
                      useTasks
                        .getState()
                        .act(task.id, (api) =>
                          api.removeLink(task.space_id, task.id, held.link.id),
                        ),
                    ),
                },
              ]
            : []
        }
      />
    </View>
  );
}

export function AddLinkSheet({
  task,
  open,
  onClose,
}: {
  task: SpaceTask;
  open: boolean;
  onClose: () => void;
}) {
  const [url, setUrl] = useState("");
  const [title, setTitle] = useState("");
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setUrl("");
      setTitle("");
    }
  }
  return (
    <ConfirmSheet
      open={open}
      onClose={onClose}
      title="Add link"
      confirm="Add link"
      disabled={!url.trim()}
      onConfirm={() =>
        useTasks
          .getState()
          .act(task.id, (api) => api.addLink(task.space_id, task.id, linkHref(url), title.trim()))
      }
    >
      <Field
        autoFocus
        label="Link"
        value={url}
        onChangeText={setUrl}
        placeholder="https://"
        keyboardType="url"
        autoCapitalize="none"
        autoCorrect={false}
      />
      <Field label="Title (optional)" value={title} onChangeText={setTitle} maxLength={200} />
    </ConfirmSheet>
  );
}
