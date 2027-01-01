import type { GitRepoStatus, WorkingDiffScope } from "@misty/core/git/repositoryTypes";
import { commitChoice } from "@misty/core/git/workingTree";
import { Button, ButtonPair, IconButton, Notice, Spinner, Text, TextField } from "@misty-ui/mobile";
import { FilePenLine } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { askWorkspace, useDoing } from "@/state/asked";
import { requirePresenceStepUp } from "@/state/presenceLock";
import { askForDraft } from "./sourceDraft";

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
  const can =
    choice.possible && !choice.conflicts && !disabled && !doing && Boolean(message.trim());
  const commit = (push: boolean) =>
    void run(push ? "push" : "commit", async () => {
      if (push) await requirePresenceStepUp("Confirm pushing commits to the remote repository");
      const done = await askWorkspace(workspaceId, "git.commit", {
        message: message.trim(),
        push,
        selection: choice.selection,
      });
      setMessage("");
      setPushError(done.pushError);
    });
  const push = () =>
    void run("again", async () => {
      await requirePresenceStepUp("Confirm pushing commits to the remote repository");
      await askWorkspace(workspaceId, "git.push", {});
      setPushError(undefined);
    });
  // An agent on the computer writes it, once the person sends what it is asked.
  const draft = () =>
    void run("draft", () =>
      askForDraft(workspaceId, { kind: "commit", staged: choice.selection === "staged" }),
    );
  if (pushError)
    return (
      <View className="gap-2.5 px-3 pt-2">
        <Notice
          message={`Your commit is saved, but it wasn’t pushed.\n\n${problem ?? pushError}`}
        />
        <ButtonPair>
          <Button
            size="lg"
            variant="quiet"
            label="Not now"
            disabled={Boolean(doing)}
            onPress={() => setPushError(undefined)}
          />
          <Button
            size="lg"
            variant="primary"
            label="Push again"
            busy={Boolean(doing)}
            onPress={push}
          />
        </ButtonPair>
      </View>
    );
  if (!choice.possible && !choice.conflicts && !choice.problem) return null;
  return (
    <View className="gap-2 border-t-[0.5px] border-charcoal-border px-3 pt-2.5">
      {problem ? <Notice tone="error" message={problem} /> : null}
      {choice.problem ? (
        <Text size="meta" tone={choice.conflicts ? "waiting" : "muted"} className="px-1">
          {choice.problem}
        </Text>
      ) : null}
      <View className="flex-row items-end gap-1">
        <TextField
          multiline
          label="Commit message"
          value={message}
          onChangeText={setMessage}
          editable={!doing}
          className="max-h-32 flex-1"
        />
        <View className="min-h-10 justify-center">
          {doing === "draft" ? (
            <View className="size-8 items-center justify-center">
              <Spinner label="Preparing the draft" />
            </View>
          ) : (
            <IconButton
              label="Draft commit message"
              icon={FilePenLine}
              disabled={!choice.possible || choice.conflicts || disabled || Boolean(doing)}
              onPress={draft}
            />
          )}
        </View>
      </View>
      <ButtonPair>
        <Button
          size="lg"
          label={choice.label}
          busy={doing === "commit"}
          disabled={!can}
          onPress={() => commit(false)}
        />
        <Button
          size="lg"
          variant="primary"
          label="Commit and push"
          accessibilityLabel={choice.pushLabel}
          busy={doing === "push"}
          disabled={!can}
          onPress={() => commit(true)}
        />
      </ButtonPair>
    </View>
  );
}
