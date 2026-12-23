import type { GitRepoStatus, WorkingDiffScope } from "@misty/work/git/repository_types";
import { commitChoice } from "@misty/work/git/working_tree";
import { Button, ButtonPair, Notice, Text, TextField } from "@misty/ui-native";
import { useState } from "react";
import { View } from "react-native";
import { askWorkspace, useDoing } from "@/model/asked";

/** What is written about the changes, and the buttons that commit them. */
export function CommitBar({
  workspaceId,
  status,
  scope,
  query,
  disabled,
}: {
  workspaceId: string;
  status: GitRepoStatus;
  scope: WorkingDiffScope;
  query: string;
  disabled: boolean;
}) {
  const [message, setMessage] = useState("");
  /** The commit is made, but its push was turned away. */
  const [pushError, setPushError] = useState<string>();
  const { doing, problem, run } = useDoing();
  const choice = commitChoice(status, scope, query);
  const can = choice.possible && !choice.conflicts && !disabled && !doing && Boolean(message.trim());
  const commit = (push: boolean) =>
    void run(push ? "push" : "commit", async () => {
      const done = await askWorkspace(workspaceId, "git.commit", { message: message.trim(), push, selection: choice.selection });
      setMessage("");
      setPushError(done.pushError);
    });
  const push = () =>
    void run("again", async () => {
      await askWorkspace(workspaceId, "git.push", {});
      setPushError(undefined);
    });
  if (pushError)
    return (
      <View className="gap-2.5 px-3 pt-2">
        <Notice message={`Your commit is saved, but it wasn’t pushed.\n\n${problem ?? pushError}`} />
        <ButtonPair>
          <Button size="lg" variant="quiet" label="Not now" disabled={Boolean(doing)} onPress={() => setPushError(undefined)} />
          <Button size="lg" variant="primary" label="Push again" busy={Boolean(doing)} onPress={push} />
        </ButtonPair>
      </View>
    );
  if (!choice.possible && !choice.conflicts && !choice.problem) return null;
  return (
    <View className="gap-2 border-t-[0.5px] border-charcoal-border px-3 pt-2.5">
      {problem ? <Notice tone="error" message={problem} /> : null}
      {choice.problem ? <Text size="meta" tone={choice.conflicts ? "waiting" : "muted"} className="px-1">{choice.problem}</Text> : null}
      <TextField multiline label="Commit message" value={message} onChangeText={setMessage} editable={!doing} className="max-h-32" />
      <ButtonPair>
        <Button size="lg" label={choice.label} busy={doing === "commit"} disabled={!can} onPress={() => commit(false)} />
        <Button size="lg" variant="primary" label="Commit and push" accessibilityLabel={choice.pushLabel} busy={doing === "push"} disabled={!can} onPress={() => commit(true)} />
      </ButtonPair>
    </View>
  );
}
