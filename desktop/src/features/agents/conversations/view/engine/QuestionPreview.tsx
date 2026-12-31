import { memo } from "react";
import Markdown from "react-markdown";
import remarkGfm from "remark-gfm";
import { Prose, ProseTable } from "@misty-ui/desktop";

// Provider text is display only. Do not resolve workspace paths, render HTML,
// navigate links or fetch remote images just because a question was shown.
export default memo(function QuestionPreview({ text }: { text: string }) {
  return (
    <Prose
      size="meta"
      className="misty-scrollbar-stable max-h-48 overflow-auto whitespace-pre-line [overflow-wrap:anywhere]"
    >
      <Markdown
        skipHtml
        remarkPlugins={[remarkGfm]}
        components={{
          table: ({ children }) => <ProseTable>{children}</ProseTable>,
          a: ({ children }) => <>{children}</>,
          img: ({ alt }) => alt || "Image",
        }}
      >
        {text}
      </Markdown>
    </Prose>
  );
});
