import { useEffect, useState } from "react";
import { LanguageDescription } from "@codemirror/language";
import { languages } from "@codemirror/language-data";
import type { Extension } from "@codemirror/state";

/** The syntax support for a file, by its name; empty until its language has loaded. */
export function useFileLanguage(name: string): Extension[] {
  const [languageExtension, setLanguageExtension] = useState<Extension[]>([]);

  useEffect(() => {
    let cancelled = false;
    setLanguageExtension([]);
    const described = LanguageDescription.matchFilename(languages, name);
    if (!described) return;
    void described
      .load()
      .then((support) => !cancelled && setLanguageExtension([support]))
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [name]);

  return languageExtension;
}
