import {
  ArtifactHtmlPreview,
  CopyButton,
  ProseCode,
  Surface,
  WireframeBlock,
} from "@misty-ui/desktop";
import { createContext, Fragment, memo, useContext, useRef, type ReactNode } from "react";
import { ReplyDiagram } from "@/features/agents/conversations/view/ReplyDiagram";
import { closedFence, useCodeTokens } from "./streaming/shikiTokens";

/** The text a code block came from, and whether it is still being written. */
export const MarkdownSource = createContext({ source: "", live: false });

function isRenderableHtmlSnippet(lang: string, code: string): boolean {
  const lower = lang.toLowerCase();
  const trimmed = code.trim();
  if (!trimmed || trimmed.length < 24) return false;
  if (lower === "svg") return /^<svg[\s>]/i.test(trimmed);
  if (lower !== "html" && lower !== "htm") return false;
  return (
    /<(?:!doctype\s+html|html|head|body|style|script|div|main|section|canvas|svg|form|table)\b/i.test(
      trimmed,
    ) && trimmed.includes("</")
  );
}

export const CodeBlock = memo(function CodeBlock({
  language,
  code,
  start,
  end,
  children,
}: {
  language?: string;
  code: string;
  start?: number;
  end?: number;
  children: ReactNode;
}) {
  const pre = useRef<HTMLPreElement>(null);
  const { source, live } = useContext(MarkdownSource);
  const settled = !live || (start != null && end != null && closedFence(source.slice(start, end)));
  const normalizedLang = (language ?? "").trim().toLowerCase();
  const lines = useCodeTokens(code, language, settled);

  if (settled && normalizedLang === "mermaid") {
    return <ReplyDiagram code={code} />;
  }
  if (settled && normalizedLang === "wireframe") {
    return <WireframeBlock code={code} />;
  }
  if (settled && isRenderableHtmlSnippet(normalizedLang, code)) {
    const title = normalizedLang === "svg" ? "SVG preview" : "HTML artifact preview";
    return (
      <Surface tone="card" edge="strong" radius="lg" className="my-2 overflow-hidden p-2">
        <ArtifactHtmlPreview name={title} text={code} defaultInteractive />
      </Surface>
    );
  }

  return (
    <ProseCode
      ref={pre}
      language={language}
      actions={
        <CopyButton label="Copy code" size="sm" value={() => pre.current?.textContent ?? ""} />
      }
    >
      {lines ? (
        <code>
          {lines.map((line, row) => (
            <Fragment key={row}>
              {row ? "\n" : null}
              {line.map((token, index) => (
                <span key={index} style={{ color: token.color }}>
                  {token.content}
                </span>
              ))}
            </Fragment>
          ))}
        </code>
      ) : (
        children
      )}
    </ProseCode>
  );
});
