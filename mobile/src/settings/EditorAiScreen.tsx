import { CURATED_OPENROUTER_MODELS, type OpenRouterModel, type OpenRouterSpending } from "@misty/work/project/editor_ai";
import { BottomSheet, Button, ChoiceRow, ConfirmSheet, GroupRow, Notice, PasswordField, RowGroup, SearchField, SectionHeading, SwitchRow, Text } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { KeyRound, RefreshCw } from "lucide-react-native";
import { useCallback, useEffect, useState } from "react";
import { View } from "react-native";
import { lookForKey, removeKey, saveKey, setEditorAi, useEditorAi } from "@/editor/editor_ai";
import { reasonOf } from "@/model/reason";
import type { Pages } from "@/shell/pages";
import { phoneWord } from "@/shell/this_phone";
import { hasEngine } from "../../modules/session";
import { openRouterModels, openRouterSpending } from "../../modules/session/code_ai";
import { SettingsPage } from "./SettingsPage";

const dollars = (amount: number) => `$${amount.toFixed(4)}`;
const spent = ({ usage, limitRemaining }: OpenRouterSpending) =>
  limitRemaining === null ? `${dollars(usage)} used` : `${dollars(usage)} used, ${dollars(limitRemaining)} remaining`;
const mostModels = 60;

/** The person's own OpenRouter key for AI in code, and what it is used for. The key goes in here and never comes back out. */
export function EditorAiScreen({ navigation }: NativeStackScreenProps<Pages, "EditorAi">) {
  const { settings, hasKey } = useEditorAi();
  const [spending, setSpending] = useState<OpenRouterSpending>();
  const [reading, setReading] = useState(false);
  const [models, setModels] = useState<OpenRouterModel[]>([]);
  const [problem, setProblem] = useState<string>();
  const [sheet, setSheet] = useState<"key" | "remove" | "inlineEditModel" | "autocompleteModel">();
  const [typed, setTyped] = useState("");
  const close = () => setSheet(undefined);

  const read = useCallback(async () => {
    setReading(true);
    setProblem(undefined);
    try {
      setSpending(await openRouterSpending());
      setModels(await openRouterModels());
    } catch (error) {
      setProblem(reasonOf(error));
    } finally {
      setReading(false);
    }
  }, []);
  useEffect(() => void lookForKey().catch((error: unknown) => setProblem(reasonOf(error))), []);
  // Nothing goes to OpenRouter before there is a key.
  useEffect(() => {
    if (hasKey) void read();
  }, [hasKey, read]);

  const known = [...CURATED_OPENROUTER_MODELS, ...models.filter(({ id }) => !CURATED_OPENROUTER_MODELS.some((model) => model.id === id))];
  const nameOf = (id: string) => known.find((model) => model.id === id)?.name ?? id;
  const picking = sheet === "inlineEditModel" || sheet === "autocompleteModel" ? sheet : undefined;
  return (
    <SettingsPage title="AI in code" onBack={navigation.goBack}>
      {hasEngine ? null : <Notice tone="error" className="mx-3" message="This build of Misty can’t keep a key." />}
      {problem ? <Notice tone="error" className="mx-3" message={problem} action={hasKey ? { label: "Try again", onPress: () => void read() } : undefined} /> : null}
      <View>
        <SectionHeading title="OpenRouter" />
        <RowGroup note={`Requests go straight from this ${phoneWord} to OpenRouter, using providers that don’t collect code. Files that may hold secrets, like .env, are never sent. The key stays in this ${phoneWord}’s secure storage and never syncs.`}>
          <GroupRow
            acts
            label="API key"
            icon={KeyRound}
            value={hasKey === undefined ? undefined : hasKey ? "Saved" : "None"}
            disabled={!hasEngine}
            onPress={() => {
              setTyped("");
              setSheet("key");
            }}
          />
          {hasKey ? <GroupRow acts label="Spending" icon={RefreshCw} line={spending ? spent(spending) : reading ? "Reading" : "Unavailable"} busy={reading} onPress={() => void read()} /> : null}
          {hasKey ? <GroupRow acts danger label="Remove the key" onPress={() => setSheet("remove")} /> : null}
        </RowGroup>
      </View>
      <View>
        <SectionHeading title="Edit with AI" />
        <RowGroup note="Changes the code you select. Without a key, your request goes to your own agent.">
          <SwitchRow label="Edit with AI" on={settings.inlineEditEnabled} onChange={(on) => setEditorAi({ inlineEditEnabled: on })} />
          <GroupRow label="Model" value={nameOf(settings.inlineEditModel)} disabled={!hasKey || !settings.inlineEditEnabled} onPress={() => setSheet("inlineEditModel")} />
        </RowGroup>
      </View>
      <View>
        <SectionHeading title="Autocomplete" />
        <RowGroup note={hasKey ? "Shows grey suggestions as you type. Press tab on the key bar to take one." : "Add an API key to turn this on."}>
          <SwitchRow
            label="Suggest code as I type"
            on={settings.autocompleteEnabled}
            disabled={!hasKey && !settings.autocompleteEnabled}
            onChange={(on) => setEditorAi({ autocompleteEnabled: on })}
          />
          <GroupRow label="Model" value={nameOf(settings.autocompleteModel)} disabled={!hasKey || !settings.autocompleteEnabled} onPress={() => setSheet("autocompleteModel")} />
        </RowGroup>
      </View>
      <ConfirmSheet
        open={sheet === "key"}
        onClose={close}
        title={hasKey ? "Replace the OpenRouter key" : "Add an OpenRouter key"}
        body={`It is kept in this ${phoneWord}’s secure storage. Misty can use it but never shows it again.`}
        confirm="Save"
        disabled={!typed.trim()}
        onConfirm={async () => {
          const replaces = hasKey;
          await saveKey(typed);
          setTyped("");
          // Another key has its own spending and models.
          if (replaces) void read();
        }}
      >
        {(submit) => <PasswordField foreign label="API key" placeholder="sk-or-v1-…" autoFocus value={typed} onChangeText={setTyped} onSubmitEditing={submit} />}
      </ConfirmSheet>
      <ConfirmSheet
        open={sheet === "remove"}
        onClose={close}
        title="Remove the OpenRouter key?"
        body="Autocomplete stops, and edits with AI go to your own agent."
        confirm="Remove"
        danger
        onConfirm={async () => {
          await removeKey();
          setSpending(undefined);
          setModels([]);
        }}
      />
      <ModelSheet
        open={Boolean(picking)}
        models={known}
        chosen={picking ? settings[picking] : undefined}
        onClose={close}
        onPick={(id) => {
          if (picking) setEditorAi({ [picking]: id });
          close();
        }}
      />
    </SettingsPage>
  );
}

function ModelSheet({ open, models, chosen, onPick, onClose }: { open: boolean; models: readonly { id: string; name: string }[]; chosen?: string; onPick: (id: string) => void; onClose: () => void }) {
  const [query, setQuery] = useState("");
  const words = query.trim().toLowerCase();
  const found = models.filter(({ id, name }) => !words || `${name} ${id}`.toLowerCase().includes(words));
  return (
    <BottomSheet full open={open} onClose={onClose} title="Model" footer={<Button size="lg" variant="secondary" label="Cancel" onPress={onClose} className="mx-3 mt-2" />}>
      <SearchField label="Search models" value={query} onChangeText={setQuery} className="mx-3 mb-2" />
      <RowGroup note={found.length > mostModels ? "Search to see more." : undefined}>
        {found.slice(0, mostModels).map(({ id, name }) => (
          <ChoiceRow key={id} label={name} line={id} selected={id === chosen} onPress={() => onPick(id)} />
        ))}
      </RowGroup>
      {found.length ? null : <Text tone="muted" className="px-6 pt-4 text-center">{`No model matches “${query.trim()}”`}</Text>}
    </BottomSheet>
  );
}
