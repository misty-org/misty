const KEPT = new Set(
  "P,PRE,CODE,SPAN,EM,STRONG,B,I,DEL,UL,OL,LI,BR,HR,BLOCKQUOTE,H1,H2,H3,H4,H5,H6,TABLE,THEAD,TBODY,TR,TH,TD".split(
    ",",
  ),
);
const DROPPED = new Set([
  "SCRIPT",
  "STYLE",
  "TEMPLATE",
  "IFRAME",
  "OBJECT",
  "EMBED",
  "SVG",
  "MATH",
]);

/**
 * What a language server says about code comes from the project and its libraries, so only plain
 * formatting gets through: no scripts, pictures, links or styles.
 */
export function safeDocsHtml(html: string): string {
  const page = new DOMParser().parseFromString(html, "text/html");
  for (const element of [...page.body.querySelectorAll("*")]) {
    const tag = element.tagName.toUpperCase();
    if (DROPPED.has(tag)) element.remove();
    else if (!KEPT.has(tag)) element.replaceWith(...element.childNodes);
    else
      for (const { name } of [...element.attributes])
        if (name !== "class") element.removeAttribute(name);
  }
  return page.body.innerHTML;
}
