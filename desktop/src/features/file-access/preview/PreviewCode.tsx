import { Fragment, memo, useEffect, useState } from "react";
import type { ThemedToken } from "shiki/core";
import {
  CodeBlock,
  CodeText,
  CopyButton,
  Prose,
  ProseCode,
  type CodeLanguage as BlockLanguage,
} from "@misty-ui/desktop";
import { codeLanguage } from "@/shared/lib/highlight/codeLanguages";

// Each token is an element, so a very long file stays in one color instead of freezing the pane.
const COLORED_MAX = 60_000;

/** What CodeBlock colors by itself; every other language gets the colors code has in a chat. */
const blockLanguages: Record<string, BlockLanguage> = {
  typescript: "ts",
  javascript: "ts",
  tsx: "tsx",
  jsx: "tsx",
  css: "css",
  json: "json",
  shellscript: "bash",
};

function useTokens(code: string, language: string | undefined) {
  const [colored, setColored] = useState<{
    code: string;
    language: string;
    lines: ThemedToken[][];
  }>();
  useEffect(() => {
    if (!language || code.length > COLORED_MAX) return;
    let live = true;
    void import("@/shared/lib/highlight/shikiHighlighter")
      .then(({ tokenize }) => tokenize(code, language))
      .then(
        (lines) => live && setColored({ code, language, lines }),
        () => undefined,
      );
    return () => {
      live = false;
    };
  }, [code, language]);
  return colored?.code === code && colored.language === language ? colored.lines : undefined;
}

/** Code inside rich text, or in a language CodeBlock doesn't color. It needs a Prose around it. */
export const PreviewProseCode = memo(function PreviewProseCode({
  code,
  language,
  copy = true,
}: {
  code: string;
  language: string;
  copy?: boolean;
}) {
  const lines = useTokens(code, codeLanguage(language));
  return (
    <ProseCode
      language={language}
      actions={copy ? <CopyButton label="Copy" size="sm" value={code} /> : undefined}
    >
      <code>
        {lines
          ? lines.map((line, row) => (
              <Fragment key={row}>
                {row ? "\n" : null}
                {line.map((token, index) => (
                  <span key={index} style={{ color: token.color }}>
                    {token.content}
                  </span>
                ))}
              </Fragment>
            ))
          : code}
      </code>
    </ProseCode>
  );
});

/** A text file: code in its colors, anything else as plain text. */
export const PreviewCode = memo(function PreviewCode({
  code,
  extension,
  whole,
}: {
  code: string;
  extension: string;
  /** False when only the start was read: copying that would look like copying the file. */
  whole: boolean;
}) {
  const language = codeLanguage(extension);
  if (!language)
    return (
      <CodeText size="meta" tone="muted" className="text-left">
        {code}
      </CodeText>
    );
  const block = blockLanguages[language];
  if (block)
    return (
      <CodeBlock
        code={code}
        language={code.length > COLORED_MAX ? undefined : block}
        wrap
        copy={whole}
        className="text-left"
      />
    );
  return (
    <Prose className="text-left">
      <PreviewProseCode code={code} language={language} copy={whole} />
    </Prose>
  );
});
