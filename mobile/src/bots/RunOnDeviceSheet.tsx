import type { BotRecord } from "@misty/work/bots/bot_identity";
import { workOn } from "@misty/work/bots/delegations";
import { BottomSheet, Button, ButtonPair, Field, Icon, Notice, OptionRow, SectionHeading } from "@misty/ui-native";
import { Monitor } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { useBots } from "@/model/bot_store";
import { useStore } from "@/model/store";
import { WorkspaceOptions } from "@/workspaces/WorkspaceOptions";

/** Has a Bot work in a workspace on the device the owner picks. */
export function RunOnDeviceSheet({ bot, open, onClose, onStarted }: { bot: BotRecord; open: boolean; onClose: () => void; onStarted: (id: string) => void }) {
  const { workspaces, computers } = useStore();
  const [device, setDevice] = useState<string>();
  const [picked, setPicked] = useState<string>();
  const [prompt, setPrompt] = useState("");
  const { doing, problem, run } = useDoing();
  const computer = computers.find((item) => item.id === device) ?? computers.find((item) => item.online) ?? computers[0];
  const here = workspaces.filter((item) => item.computerId === computer?.id);
  const workspace = here.find((item) => item.id === picked) ?? here[0];
  const start = () =>
    run("start", async () => {
      if (!workspace || !computer) return;
      const { delegationId } = await useBots.getState().runOnDevice(workOn(bot, { computer, workspace }, prompt.trim()));
      setPrompt("");
      onClose();
      onStarted(delegationId);
    });
  return (
    <BottomSheet
      full
      open={open}
      onClose={onClose}
      title="Run on a device"
      footer={
        <ButtonPair className="px-3 pt-2">
          <Button size="lg" variant="quiet" label="Cancel" onPress={onClose} />
          <Button size="lg" variant="primary" label="Run" busy={Boolean(doing)} disabled={!workspace || !computer?.online || !prompt.trim()} onPress={() => void start()} />
        </ButtonPair>
      }
    >
      <View className="gap-3 px-3">
        <Field autoFocus multiline label="What should it do?" value={prompt} onChangeText={setPrompt} className="min-h-24" />
        {problem ? <Notice tone="error" message={problem} /> : null}
        {computer && !computer.online ? <Notice message={`${computer.name} is asleep or offline. Pick another device or wake it.`} /> : null}
      </View>
      <View accessibilityRole="radiogroup" accessibilityLabel="Device">
        <SectionHeading title="Device" />
        {computers.map((item) => (
          <OptionRow
            key={item.id}
            label={item.name}
            detail={item.online ? undefined : "Asleep or offline"}
            mark={<Icon icon={Monitor} color="cream-muted" />}
            selected={item.id === computer?.id}
            onPress={() => setDevice(item.id)}
          />
        ))}
      </View>
      <WorkspaceOptions computerId={computer?.id} picked={workspace?.id} onPick={setPicked} asleep={(name) => `${name}, offline`} />
    </BottomSheet>
  );
}
