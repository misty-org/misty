import { BottomSheet, Button, Icon, Mark, MenuBullet, Press, SectionHeading, Text, cn, useThemeColor } from "@misty/ui-native";
import { Folder } from "lucide-react-native";
import { useState, type ReactNode } from "react";
import { TextInput, View } from "react-native";
import { useStore } from "@/model/store";
import { engineNames, type Engine } from "@/model/types";

export function NewConversationSheet({
  open,
  onClose,
  onStarted,
}: {
  open: boolean;
  onClose: () => void;
  onStarted: (id: string) => void;
}) {
  const { workspaces, computers, start } = useStore();
  const [prompt, setPrompt] = useState("");
  const [workspaceId, setWorkspaceId] = useState(workspaces[0]?.id ?? "");
  const [engine, setEngine] = useState<Engine>("claude");
  const muted = useThemeColor("cream-muted");
  const bright = useThemeColor("cream-bright");
  return (
    <BottomSheet
      full
      open={open}
      onClose={onClose}
      title="New conversation"
      footer={
        <View className="flex-row gap-2 px-3 pt-2">
          <Button size="lg" variant="quiet" label="Cancel" onPress={onClose} className="flex-1" />
          <Button
            size="lg"
            variant="primary"
            label="Start"
            className="flex-1"
            disabled={!prompt.trim() || !workspaceId}
            onPress={() => {
              const id = start({ prompt: prompt.trim(), workspaceId, engine });
              setPrompt("");
              onClose();
              onStarted(id);
            }}
          />
        </View>
      }
    >
      <TextInput
        autoFocus
        multiline
        value={prompt}
        onChangeText={setPrompt}
        placeholder="What should it do?"
        accessibilityLabel="What should it do?"
        placeholderTextColor={muted}
        selectionColor={bright}
        className="mx-3 mt-1 mb-2 min-h-24 rounded-lg bg-row-hover px-3 py-2.5 font-sans text-[16px] text-cream"
      />
      <SectionHeading title="Agent" />
      {(Object.keys(engineNames) as Engine[]).map((id) => (
        <Choice key={id} label={engineNames[id]} mark={<Mark of={`engine:${id}`} />} selected={id === engine} onPress={() => setEngine(id)} />
      ))}
      <SectionHeading title="Workspace" />
      {workspaces.map((item) => {
        const computer = computers.find((each) => each.id === item.computerId);
        return (
          <Choice
            key={item.id}
            label={item.name}
            detail={computer?.online ? computer.name : `${computer?.name} is offline`}
            disabled={!computer?.online}
            mark={<Icon icon={Folder} color="cream-muted" />}
            selected={item.id === workspaceId}
            onPress={() => setWorkspaceId(item.id)}
          />
        );
      })}
    </BottomSheet>
  );
}

function Choice({
  label,
  detail,
  mark,
  selected,
  disabled,
  onPress,
}: {
  label: string;
  detail?: string;
  mark: ReactNode;
  selected: boolean;
  disabled?: boolean;
  onPress: () => void;
}) {
  return (
    <Press
      scrolls
      disabled={disabled}
      accessibilityRole="radio"
      accessibilityLabel={detail ? `${label}, ${detail}` : label}
      accessibilityState={{ checked: selected, disabled }}
      wash="rounded-lg bg-charcoal-hover"
      className={cn("mx-2 min-h-11 flex-row items-center gap-3 rounded-lg px-2 py-1", disabled && "opacity-50")}
      onPress={onPress}
    >
      {mark}
      <Text className="flex-1">{label}</Text>
      {detail ? <Text size="meta" tone="muted">{detail}</Text> : null}
      <MenuBullet selected={selected} />
    </Press>
  );
}
