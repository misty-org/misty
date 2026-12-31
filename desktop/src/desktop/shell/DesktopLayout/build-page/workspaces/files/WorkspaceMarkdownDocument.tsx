import { parseMarkdownDocLinkHref, remarkMarkdownDocLinks } from "./markdownDocLinks";
import Markdown from "react-markdown";
import remarkGfm from "remark-gfm";
import { InlineLink, Prose, ProseTable, notify } from "@misty-ui/desktop";
import { openSystemExternalLink } from "@/shared/platform/openExternalLink";
import { workspaceLinkTarget, type FileTarget } from "./workspaceFilesHelpers";

// Workspace documents cannot use chat's path resolver or image transport.
// Never load a URL, image or arbitrary mark-up merely by rendering a file.
export default function WorkspaceMarkdownDocument({
  text,
  path,
  onOpen,
  onDocument,
}: {
  text: string;
  path: string;
  onOpen(target: FileTarget): void;
  onDocument?(target: string): void;
}) {
  return (
    <Prose size="page">
      <Markdown
        skipHtml
        remarkPlugins={[remarkGfm, remarkMarkdownDocLinks]}
        components={{
          table: ({ children }) => <ProseTable>{children}</ProseTable>,
          img: ({ alt }) => alt || "Image",
          a: ({ href, children }) => {
            if (!href) return <>{children}</>;
            const document = parseMarkdownDocLinkHref(href);
            if (document !== null)
              return onDocument ? (
                <InlineLink title={document} onClick={() => onDocument(document)}>
                  {children}
                </InlineLink>
              ) : (
                <>{children}</>
              );
            if (/^https?:\/\//i.test(href))
              return (
                <InlineLink
                  title={href}
                  onClick={() => {
                    void openSystemExternalLink(href).catch(() =>
                      notify({ tone: "error", message: "Couldn’t open this link." }),
                    );
                  }}
                >
                  {children}
                </InlineLink>
              );
            const target = workspaceLinkTarget(path, href);
            return target ? (
              <InlineLink title={target.relative} onClick={() => onOpen(target)}>
                {children}
              </InlineLink>
            ) : (
              <>{children}</>
            );
          },
        }}
      >
        {text}
      </Markdown>
    </Prose>
  );
}
