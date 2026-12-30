// A diagram in a reply is written by an agent, which may repeat what a website or a file told it.
// The renderer runs no scripts, but a picture, a style or an icon in it would still be fetched, and
// the address could carry what the agent read.

const settings = /%%\s*\{[\s\S]*?\}\s*%%/g;
const frontmatter = /^\s*-{3}[^\S\n]*\n([\s\S]*?)\n-{3}[^\n]*(?:\n|$)/;

const fetchingTag =
  /<\s*(?:audio|embed|iframe|image|img|input|link|object|picture|script|source|style|svg|track|use|video)\b/i;
const fetchingAttribute =
  /<\s*[a-z][^>]*[\s"'/](?:action|background|data|href|poster|src|srcset|style)\s*=/i;

const fetches = [
  // Styles, and the backslashes that could spell one of these another way.
  /(?:\burl|image-set|cross-fade)\(/i,
  /@import/i,
  /(?:^|[;\n])\s*(?:style|classDef|linkStyle)\b[^\n]*\\/i,
  // The icon of someone in a sequence diagram.
  /(?:^|[;\n])\s*properties\s/i,
  /\$sprite\s*=/i,
  fetchingTag,
  fetchingAttribute,
];

export interface DiagramSource {
  /** What to draw, without the settings it brought. Undefined when it would load something. */
  code?: string;
  title?: string;
}

/** The source of a diagram that can be drawn without anything being fetched. */
export function safeDiagram(source: string): DiagramSource {
  let code = source.replace(/\r\n?/g, "\n").replace(settings, "");
  let title: string | undefined;
  for (let match = frontmatter.exec(code); match; match = frontmatter.exec(code)) {
    title ??= /^title:[^\S\n]*(.+)$/m
      .exec(match[1]!)?.[1]
      ?.trim()
      .replace(/^(["'])(.*)\1$/, "$2");
    code = code.slice(match[0].length);
  }
  // Settings that never close, or that only appeared once others were taken out.
  if (/%%\s*\{/.test(code) || /^\s*-{3}\s*\n/.test(code)) return { title };
  if (fetches.some((pattern) => pattern.test(code))) return { title };
  // A shape's own block can name a picture, also with the word spelled in escapes.
  if (/@\s*\{/.test(code) && /\bimg\b|\\(?:[xu]|\s*\n)/i.test(code)) return { title };
  return { code: code.trim(), title };
}
