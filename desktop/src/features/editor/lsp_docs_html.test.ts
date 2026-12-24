import { expect, it } from "vitest";
import { safeDocsHtml } from "./lsp_docs_html";

it("shows a library's docs without anything that runs or loads", () => {
  const html = safeDocsHtml(
    '<p onclick="x()">Hi <a href="https://e.com">there</a><img src=x onerror=x()></p>' +
      '<script>x()</script><pre><code class="ts">a</code></pre>',
  );
  expect(html).toBe('<p>Hi there</p><pre><code class="ts">a</code></pre>');
});
