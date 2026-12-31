import { isValidElement, type ReactNode } from "react";
import ReactMarkdown, { defaultUrlTransform, type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import { InlineLink, Prose, ProseTable, Tooltip } from "@misty-ui/desktop";
import { codeLanguage } from "@/shared/lib/highlight/codeLanguages";
import { openExternalLink } from "@/shared/platform/openExternalLink";
import { PreviewProseCode } from "./PreviewCode";

const inlineImage = (url: string) => /^(?:data|blob):/i.test(url.trim());

function safeUrl(url: string, key: string): string {
  if (key === "src") return inlineImage(url) ? url : "";
  return defaultUrlTransform(url);
}

const parts: Components = {
  img: ({ src, alt }) =>
    typeof src === "string" && inlineImage(src) ? <img src={src} alt={alt ?? ""} /> : null,
  a: ({ href, children }) =>
    href && /^(?:https?:|mailto:)/i.test(href) ? (
      <Tooltip content={href}>
        <InlineLink onClick={() => void openExternalLink(href).catch(() => undefined)}>
          {children}
        </InlineLink>
      </Tooltip>
    ) : (
      <>{children}</>
    ),
  table: ({ children }) => <ProseTable>{children}</ProseTable>,
  pre: ({ children }) => {
    const code = isValidElement<{ className?: string; children?: ReactNode }>(children)
      ? children.props
      : undefined;
    const language = /language-(\S+)/.exec(code?.className ?? "")?.[1];
    if (!language || !codeLanguage(language) || typeof code?.children !== "string")
      return <pre>{children}</pre>;
    return <PreviewProseCode code={code.children.replace(/\n$/, "")} language={language} />;
  },
};

export function PreviewMarkdown({ text }: { text: string }) {
  return (
    <Prose size="body">
      <ReactMarkdown remarkPlugins={[remarkGfm]} urlTransform={safeUrl} components={parts}>
        {text}
      </ReactMarkdown>
    </Prose>
  );
}
