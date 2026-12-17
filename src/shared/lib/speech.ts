// Ported from T3 Code packages/shared/src/speech.ts at 3230a8a3, MIT © 2026 T3 Tools Inc.
/** Resolve the language the model can produce from the requested language. */
export function effectiveSpeechLanguage(
  model: { readonly languages: readonly string[]; readonly supportsLanguageDetection: boolean },
  intent: string,
): string {
  if (model.languages.length === 1) return model.languages[0]!;
  if (intent !== "auto" && model.languages.includes(intent)) return intent;
  if (model.supportsLanguageDetection) return "auto";
  return model.languages.find((language) => language === "en") ?? model.languages[0] ?? "auto";
}

/** The final byte count can arrive before the download finishes writing to disk. */
export function speechModelDownloadPercent(downloaded: number, size: number) {
  return Math.min(99, Math.floor((downloaded * 100) / size));
}

export const languages =
  "ar bg ca cs da de el en es fa fi fr hi hr hu id it ja ko mk ms nl pl pt ro ru sk sv th tr uk ur vi zh".split(
    " ",
  );

// Only offer translation for a selected local model. An older host, a
// configured server, or a fallback model never opts a draft into translation.
export function draftSpeechOptions(
  modelId: string,
  config: { mode: string; model: string; language?: string; translateDrafts?: boolean },
) {
  const multilingual = modelId === "ggml-small" || modelId === "ggml-base";
  const selected = config.mode === "cli" && config.model === modelId;
  const intent = selected && config.language ? config.language : "auto";
  const language = effectiveSpeechLanguage(
    { languages: multilingual ? languages : ["en"], supportsLanguageDetection: multilingual },
    intent,
  );
  return {
    language,
    ...(selected && multilingual && config.translateDrafts === true
      ? { translateToEnglish: true }
      : {}),
  };
}
