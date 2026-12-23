import type { BotRecord } from "@misty/work/bots/bot_identity";
import { handedTo } from "@misty/work/bots/delegations";
import { BottomSheet, Button, ButtonPair, Field, Notice } from "@misty/ui-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { useBots } from "@/model/bot_store";
import { useStore } from "@/model/store";
import { WorkspaceOptions } from "@/workspaces/WorkspaceOptions";

/** Gives part of a Bot's work to an agent in one of the owner's workspaces. */
export function HandOffSheet({ bot, open, onClose, onHanded }: { bot: BotRecord; open: boolean; onClose: () => void; onHanded: (id: string) => void }) {
  const { workspaces, computers } = useStore();
  const [picked, setPicked] = useState<string>();
  const [prompt, setPrompt] = useState("");
  const { doing, problem, run } = useDoing();
  const workspace = workspaces.find((item) => item.id === picked) ?? workspaces[0];
  const computer = computers.find((item) => item.id === workspace?.computerId);
  const start = () =>
    run("start", async () => {
      if (!workspace || !computer) return;
      const { delegationId } = await useBots.getState().handOff(handedTo(bot, { computer, workspace }, prompt.trim()));
      setPrompt("");
      onClose();
      onHanded(delegationId);
    });
  return (
    <BottomSheet
      full
      open={open}
      onClose={onClose}
      title="Hand off work"
      footer={
        <ButtonPair className="px-3 pt-2">
          <Button size="lg" variant="quiet" label="Cancel" onPress={onClose} />
          <Button size="lg" variant="primary" label="Hand off" busy={Boolean(doing)} disabled={!workspace || !computer?.online || !prompt.trim()} onPress={() => void start()} />
        </ButtonPair>
      }
    >
      <View className="gap-3 px-3">
        <Field autoFocus multiline label="What should the agent there do?" value={prompt} onChangeText={setPrompt} className="min-h-24" />
        {problem ? <Notice tone="error" message={problem} /> : null}
        {computer && !computer.online ? <Notice message={`${computer.name} is asleep or offline, and work never moves to another computer. Pick another workspace or wake it.`} /> : null}
      </View>
      <WorkspaceOptions picked={workspace?.id} onPick={setPicked} asleep={(name) => `${name}, offline`} />
    </BottomSheet>
  );
}
