import { describe, expect, it } from "vitest";
import { parseNetscapeBookmarksHtml } from "./browser_migration";

describe("browser_migration", () => {
  it("parses Netscape HTML bookmark exports with nested folders and filters unsafe URLs", () => {
    const html = `<!DOCTYPE NETSCAPE-Bookmark-file-1>
<DL><p>
  <DT><H3>Work</H3>
  <DL><p>
    <DT><A HREF="https://mistysys.com">Misty</A>
    <DT><A HREF="javascript:void(0)">Bookmarklet</A>
    <DT><H3>Docs</H3>
    <DL><p>
      <DT><A HREF="https://developer.mozilla.org">MDN</A>
    </DL><p>
  </DL><p>
</DL><p>`;

    const bookmarks = parseNetscapeBookmarksHtml(html);
    expect(bookmarks).toEqual([
      { title: "Misty", url: "https://mistysys.com", folder: "Work" },
      { title: "MDN", url: "https://developer.mozilla.org", folder: "Work/Docs" },
    ]);
  });
});
