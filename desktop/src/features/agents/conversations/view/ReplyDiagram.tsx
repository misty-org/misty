import { useMemo } from "react";
import { MermaidDiagramBlock, ProseCode, Text } from "@misty-ui/desktop";
import { safeDiagram } from "@misty/work/markdown/diagramSource";

/** A diagram or chart in a reply. One that would load something from the web shows as its source. */
export function ReplyDiagram({ code }: { code: string }) {
  const diagram = useMemo(() => safeDiagram(code), [code]);
  if (diagram.code !== undefined)
    return <MermaidDiagramBlock code={diagram.code} title={diagram.title} />;
  return (
    <>
      <ProseCode language="mermaid">
        <code>{code}</code>
      </ProseCode>
      <Text size="caption" tone="muted" wrap>
        Misty didn’t draw this diagram, because it could load something from the web.
      </Text>
    </>
  );
}
