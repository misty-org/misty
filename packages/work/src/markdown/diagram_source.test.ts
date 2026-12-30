import { describe, expect, it } from "vitest";
import { safeDiagram } from "./diagram_source";

describe("safeDiagram", () => {
  it("draws ordinary diagrams as they are written", () => {
    for (const code of [
      "flowchart LR\n  A[Web app] -->|https://api.example.com| B[(Data)]",
      'pie title Pets\n  "Dogs" : 386\n  "Cats" : 85',
      "classDiagram\n  Animal <|-- Duck\n  <<interface>> Animal",
      'flowchart TD\n  A["one<br/>two"] --> B\n  style A fill:#f9f,stroke:#333',
      "sequenceDiagram\n  Alice->>Bob: Hello",
      'flowchart LR\n  A@{ shape: cyl, label: "Load image (PNG)\\nfast" }',
    ])
      expect(safeDiagram(code).code).toBe(code);
  });

  it("keeps the title and takes out the settings", () => {
    const source =
      '---\ntitle: "Sales"\nconfig:\n  themeCSS: ".node{fill:red}"\n---\n%%{init: {"theme":"dark"}}%%\nflowchart LR\n  A --> B';
    expect(safeDiagram(source)).toEqual({ code: "flowchart LR\n  A --> B", title: "Sales" });
  });

  it.each([
    'flowchart LR\n  A@{ img: "https://example.invalid/a.png" }',
    'flowchart LR\n  A@{ "\\x69mg": "https://example.invalid/a.png" }',
    "flowchart LR\n  A[\"<img src='https://example.invalid/a.png'>\"]",
    "flowchart LR\n  A[\"<b style='background:red'>x</b>\"]",
    "flowchart LR\n  A\n  classDef x fill:url(https://example.invalid/a.svg)",
    "flowchart LR\n  A\n  style A background:u\\72l(https://example.invalid)",
    'sequenceDiagram\n  participant A\n  properties A: {"icon": "https://example.invalid/a.png"}',
    '%%{init: {"themeCSS": "@import x"}',
    '%%%%{init: {}}%%{init: {"theme":"dark"}}\nflowchart LR\n  A',
  ])("never draws what would load something: %s", (source) => {
    expect(safeDiagram(source).code).toBeUndefined();
  });
});
