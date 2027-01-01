/** A formula as the HTML that shows it. */
export async function noteMath(tex: string): Promise<string> {
  const [{ default: katex }] = await Promise.all([
    import("katex"),
    import("katex/dist/katex.min.css"),
  ]);
  return katex.renderToString(tex, { displayMode: true, throwOnError: false });
}
