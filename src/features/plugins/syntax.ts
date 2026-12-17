import { provideEditorSyntaxes, type EditorSyntax } from "@/shared/lib/editor_syntax";
import {
  parsePluginGrammarArtifact,
  parsePluginLanguageConfiguration,
  validatePluginGrammarIncludes,
} from "@plugin-protocol/plugins/artifacts/plugin-syntax-artifact";
import type { PluginManifest } from "@plugin-protocol/plugins/manifest/plugin-manifest";
import type { Installation } from "./library";

export function readSyntaxes(
  manifest: PluginManifest,
  files: Record<string, string>,
  assets: Record<string, string>,
): EditorSyntax[] {
  function read(path: string) {
    const value = Object.hasOwn(files, path) ? files[path] : undefined;
    if (typeof value !== "string")
      throw Error("Import the plugin folder to include its syntax files.");
    assets[path] = value;
    return value;
  }
  const syntaxes = manifest.contributes.syntaxes;
  const grammars = syntaxes.map(({ scopeName, path }) =>
    parsePluginGrammarArtifact(read(path), scopeName),
  );
  validatePluginGrammarIncludes(grammars);
  return syntaxes.map(({ configuration, ...syntax }) => ({
    ...syntax,
    grammars,
    configuration: configuration
      ? parsePluginLanguageConfiguration(read(configuration))
      : undefined,
  }));
}

export function registerSyntaxes(installed: Installation[]) {
  return provideEditorSyntaxes(
    installed.flatMap(({ enabled, release }) =>
      enabled && !release.unsupported.length ? release.syntaxes : [],
    ),
  );
}
