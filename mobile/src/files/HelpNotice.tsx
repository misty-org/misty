import { lspLanguageDisplayName } from "@misty/work/project/editor_lsp_types";
import { Button, Text } from "@misty/ui-native";
import { View } from "react-native";
import { create } from "zustand";
import { trustProject, type useCodeHelp } from "@/editor/code_help";

/** What the person put aside, until the app starts again. */
const useDismissed = create<{ keys: string[] }>(() => ({ keys: [] }));

/** What code help needs before it can run here. It never stands in the way of editing. */
export function HelpNotice({ project, help, computer }: { project: string; help: ReturnType<typeof useCodeHelp>; computer: string }) {
  const { language, status, trusted, problem, installing, install, restart } = help;
  const what = !trusted ? "trust" : problem ? "problem" : status?.state;
  const key = `${project} ${language} ${what}`;
  const dismissed = useDismissed((state) => state.keys.includes(key));
  if (!language || dismissed) return null;
  const name = lspLanguageDisplayName(language);
  const shown = !trusted
    ? { say: `Start ${name} code help on ${computer}? Language servers can run this project’s code there.`, label: "Trust project", act: () => trustProject(project, true) }
    : status?.state === "missing"
      ? { say: `${name} code help isn’t installed on ${computer}${status.installHint ? ` (${status.installHint})` : ""}.`, label: status.canInstall ? "Install" : undefined, act: () => void install() }
      : status?.state === "crashed"
        ? { say: `${name} code help stopped. Editing still works.`, label: "Restart", act: () => void restart() }
        : problem
          ? { say: problem, label: undefined, act: () => undefined }
          : undefined;
  if (!shown) return null;
  return (
    <View className="gap-1.5 border-b-[0.5px] border-charcoal-border px-3 py-2">
      <Text size="meta" tone="muted">{status?.state === "missing" && problem ? problem : shown.say}</Text>
      <View className="flex-row justify-end gap-1.5">
        <Button size="sm" variant="quiet" label="Not now" disabled={installing} onPress={() => useDismissed.setState(({ keys }) => ({ keys: [...keys, key] }))} />
        {shown.label ? <Button size="sm" variant="primary" label={shown.label} busy={installing} onPress={shown.act} /> : null}
      </View>
    </View>
  );
}
