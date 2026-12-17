import { useSyncExternalStore } from "react";
import type {
  PluginGrammarArtifact,
  PluginLanguageConfiguration,
} from "@plugin-protocol/plugins/artifacts/plugin-syntax-artifact";
import type { PluginSyntaxContribution } from "@plugin-protocol/plugins/contributions/plugin-content-pack-contributions";
import {
  matchPluginFile,
  pluginFileMatchRank,
} from "@plugin-protocol/plugins/contributions/plugin-file-match";

export type EditorSyntax = Omit<PluginSyntaxContribution, "configuration"> & {
  grammars: PluginGrammarArtifact[];
  configuration?: PluginLanguageConfiguration;
};
const listeners = new Set<() => void>();
let current: EditorSyntax[] = [];
function subscribe(onChange: () => void) {
  listeners.add(onChange);
  return () => {
    listeners.delete(onChange);
  };
}
function publish(next: EditorSyntax[]) {
  current = next;
  listeners.forEach((listener) => listener());
}

// One runtime per window. Drop the previous owner's contributions on switch.
export function provideEditorSyntaxes(syntaxes: EditorSyntax[]) {
  publish(syntaxes);
  return () => {
    if (current === syntaxes) publish([]);
  };
}

export function findSyntax(name: string) {
  let rank = 0;
  let best: EditorSyntax | undefined;
  for (const syntax of current) {
    const score = pluginFileMatchRank(matchPluginFile(name, syntax));
    if (score > rank) {
      best = syntax;
      rank = score;
    }
  }
  return best;
}

export function usePluginSyntax(name: string) {
  return useSyncExternalStore(
    subscribe,
    () => findSyntax(name),
    () => undefined,
  );
}
