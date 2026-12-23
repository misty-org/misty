import type { EngineId } from "@misty/work/engines/engine_names";
import { ActionSheet, afterSheet, ComposerFiles, IconButton, MessageComposer, Notice, SuggestionRows } from "@misty/ui-native";
import { Image } from "expo-image";
import { FileText, FolderSearch, ImagePlus, Plus, SquareSlash } from "lucide-react-native";
import { useEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import { ScrollView, View, type TextInputInstance } from "react-native";
import { kindName, kindOf, sizeText } from "@/library/kinds";
import { useAgents, useAgentSettings } from "@/model/agent_store";
import { pickFiles, pickPhotos, useDraftFiles, type DraftFile } from "@/model/draft_files";
import { policyOf, type Message } from "@/model/store";
import type { Computer } from "@/model/types";
import { AgentChips } from "./AgentChips";
import { useSuggestions } from "./use_suggestions";

const noFiles: DraftFile[] = [];

/** What an agent is told: words, files, and the model and mode to use. What isn't sent yet is kept. */
export function WorkComposer({
  draft,
  computer,
  engine,
  workspaceId,
  conversationId,
  bot,
  plain,
  prompt,
  sendLabel,
  context,
  inputRef,
  autoFocus,
  onSend,
  onStop,
}: {
  /** What the unsent words are kept under. */
  draft: string;
  /** Left out for a conversation that starts with this message, so all its settings go along. */
  conversationId?: string;
  computer?: Computer;
  engine: EngineId;
  workspaceId: string;
  /** A Bot keeps its own model and instructions, and isn't in a workspace. */
  bot?: boolean;
  /** Only words can be said now, such as what a plan should change. */
  plain?: boolean;
  prompt: string;
  sendLabel?: string;
  context?: ReactNode;
  inputRef?: RefObject<TextInputInstance | null>;
  /** The box is ready for typing as soon as it is there. */
  autoFocus?: boolean;
  /** Answers the conversation it went to. Without one, it comes back to the box. */
  onSend: (message: Message) => Promise<string | undefined>;
  onStop?: () => void;
}) {
  const own = useRef<TextInputInstance>(null);
  const input = inputRef ?? own;
  const text = useAgents((state) => state.drafts[draft] ?? "");
  const files = useDraftFiles((state) => state.byDraft[draft]) ?? noFiles;
  // A draft of its own, such as for a task, starts with the settings used last.
  const settingsOf = conversationId ?? "new";
  const settings = useAgentSettings(settingsOf, (!bot && computer?.id) || "", engine, conversationId);
  const [caret, setCaret] = useState(text.length);
  const [adding, setAdding] = useState(false);
  const [problem, setProblem] = useState<string>();
  useEffect(() => {
    if (autoFocus) input.current?.focus();
  }, [autoFocus, input]);
  const { add, remove, retry, put } = useDraftFiles.getState();
  const write = (next: string) => {
    // The caret stays as far from the end as it was, also when a suggestion fills in a word.
    setCaret((at) => next.length - (text.length - Math.min(at, text.length)));
    useAgents.getState().write(draft, next);
  };
  const { onPick, ...suggestions } = useSuggestions({ computer: bot ? undefined : computer, engine, workspaceId, text, caret, write });
  const type = (words: string) => {
    const joined = text && !/\s$/.test(text) ? `${text} ${words}` : text + words;
    useAgents.getState().write(draft, joined);
    setCaret(joined.length);
    afterSheet(() => input.current?.focus());
  };
  const choose = (pick: typeof pickFiles) =>
    afterSheet(() => {
      setProblem(undefined);
      pick().then((picked) => picked.length && add(draft, picked), (reason: Error) => setProblem(reason.message));
    });
  const submit = async () => {
    const { model, effort, mode, picked } = settings;
    const attachments = files.flatMap((file) => file.sent ?? []);
    const chosen = conversationId ? picked : { model: model.value, effort, mode: mode?.id };
    const message: Message = {
      text: text.trim(),
      ...(chosen?.model ? { model: chosen.model } : {}),
      ...(chosen?.effort ? { effort: chosen.effort } : {}),
      ...(chosen?.mode ? { approval_policy: policyOf(chosen.mode) } : {}),
      ...(attachments.length ? { attachments } : {}),
    };
    useAgents.getState().write(draft, "");
    put(draft, []);
    const sent = await onSend(message);
    if (sent) return chosen && useAgents.getState().settle(settingsOf, sent, chosen);
    // What didn't go out stays in the box, unless something else was typed since.
    if (!useAgents.getState().drafts[draft]) useAgents.getState().write(draft, text);
    put(draft, files);
  };
  return (
    <View>
      {problem ? <Notice tone="error" message={problem} className="mx-3 mb-2" /> : null}
      {plain ? null : <SuggestionRows {...suggestions} onPick={onPick} />}
      <MessageComposer
        inputRef={input}
        value={text}
        onChangeText={write}
        onCaret={setCaret}
        prompt={prompt}
        sendLabel={sendLabel}
        held={files.some((file) => file.state !== "ready")}
        context={
          <>
            {context}
            {plain ? null : (
              <ComposerFiles
                files={files.map(({ uri, mime, size, sent: _, ...file }) => ({
                  ...file,
                  kind: kindOf(file.name),
                  details: size ? sizeText(size) : kindName(file.name),
                  picture: uri && mime.startsWith("image/") ? <Image source={{ uri }} contentFit="cover" style={{ width: "100%", height: "100%" }} /> : undefined,
                }))}
                onRemove={(id) => remove(draft, id)}
                onRetry={(id) => retry(draft, id)}
              />
            )}
          </>
        }
        onSend={() => void submit()}
        onStop={onStop}
        items={
          plain ? undefined : (
            <>
              <IconButton label="Add" icon={Plus} onPress={() => setAdding(true)} />
              {bot ? null : (
                <ScrollView horizontal showsHorizontalScrollIndicator={false} keyboardShouldPersistTaps="handled" contentContainerClassName="items-center gap-1.5">
                  <AgentChips settings={settings} engine={engine} computer={computer} />
                </ScrollView>
              )}
            </>
          )
        }
      />
      <ActionSheet
        open={adding}
        onClose={() => setAdding(false)}
        label="Add"
        rows={[
          { label: "Photos", icon: ImagePlus, onPress: () => choose(pickPhotos) },
          { label: "Files", icon: FileText, onPress: () => choose(pickFiles) },
          ...(bot
            ? []
            : [
                { label: "Workspace file", icon: FolderSearch, onPress: () => type("@") },
                { label: "Command or skill", icon: SquareSlash, onPress: () => type("/") },
              ]),
        ]}
      />
    </View>
  );
}
