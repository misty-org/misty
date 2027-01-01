// Packs a folder's page into one HTML file that needs no network, for a web view in the phone app.
import react from "@vitejs/plugin-react";
import { mkdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { build, loadConfigFromFile } from "vite";

const misty = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");

/** `from` is the folder with the page's index.html, and `to` is where it goes in the phone app's assets. */
export async function pack(from, to, plugins = []) {
  process.chdir(misty);
  const desktop = await loadConfigFromFile({ command: "build", mode: "production" }, path.join(misty, ".config/vite.config.ts"), misty);
  const result = await build({
    configFile: false,
    root: from,
    mode: "production",
    logLevel: "warn",
    plugins: [...plugins, react()],
    resolve: {
      ...desktop.config.resolve,
      alias: [...desktop.config.resolve.alias, { find: /^@fontsource-variable/, replacement: path.join(misty, "../misty-ui/node_modules/@fontsource-variable") }],
    },
    define: { "process.env.NODE_ENV": '"production"', "process.env.IS_PREACT": '"false"' },
    build: {
      write: false,
      target: ["safari16.4", "chrome111"],
      assetsInlineLimit: Number.MAX_SAFE_INTEGER,
      cssCodeSplit: false,
      modulePreload: false,
      chunkSizeWarningLimit: Number.MAX_SAFE_INTEGER,
      rollupOptions: { output: { inlineDynamicImports: true } },
    },
  });

  const files = result.output;
  const html = files.find((file) => file.fileName === "index.html").source;
  const script = files.find((file) => file.type === "chunk" && file.isEntry).code;
  const styles = files.filter((file) => file.fileName.endsWith(".css")).map((file) => file.source).join("\n");
  const page = html
    .replace(/<script type="module"[^>]*><\/script>/, "")
    .replace(/<link rel="stylesheet"[^>]*>/, () => `<style>${styles.replaceAll("</style", "<\\/style")}</style>`)
    .replace("</body>", () => `<script type="module">${script.replaceAll("</script", "<\\/script").replaceAll("<!--", "<\\!--")}</script></body>`);
  if (!page.includes("<style>") || /(?:src|href)="\.?\//.test(page.slice(0, page.indexOf("<style>")))) throw new Error("The page still points at a file.");
  const file = path.join(misty, "mobile/assets", to);
  mkdirSync(path.dirname(file), { recursive: true });
  writeFileSync(file, page);
  console.log(`${path.relative(misty, file)}, ${(page.length / 1e6).toFixed(1)} MB`);
  const loose = files.filter((file) => file.fileName !== "index.html" && !file.fileName.endsWith(".css") && !file.isEntry).map((file) => file.fileName);
  if (loose.length) console.log("Left out:", loose.join(", "));
}
