import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { recoverDeadPages } from "../scripts/deadPageWatchdog.ts";
import { thirdPartyLicensesPlugin } from "../scripts/desktopLicenses.ts";
import { whenStranded } from "../scripts/stranded.ts";

const desktop = resolve(import.meta.dirname, "../desktop");
export const desktopSrcDir = resolve(desktop, "src");
export const mistyUiDir = fileURLToPath(new URL("../../misty-ui", import.meta.url));

export const SHARED_ALIASES = [
  { find: "@api", replacement: resolve(desktopSrcDir, "api") },
  { find: "@shell", replacement: resolve(desktopSrcDir, "app/desktop-shell/DesktopLayout") },
  { find: "@app", replacement: resolve(desktopSrcDir, "app") },
  { find: "@features", replacement: resolve(desktopSrcDir, "features") },
  { find: "@shared", replacement: resolve(desktopSrcDir, "shared") },
  { find: "@", replacement: desktopSrcDir },
];

export const SHARED_DEDUPE = [
  "react",
  "react-dom",
  "lucide-react",
  "yjs",
  "y-protocols",
  "react-resizable-panels",
  "prosemirror-model",
  "prosemirror-state",
  "prosemirror-transform",
  "prosemirror-view",
  "@tiptap/core",
  "@tiptap/pm",
  "@tiptap/y-tiptap",
  "@tiptap/extension-blockquote",
  "@tiptap/extension-bold",
  "@tiptap/extension-code",
  "@tiptap/extension-code-block",
  "@tiptap/extension-code-block-lowlight",
  "@tiptap/extension-collaboration",
  "@tiptap/extension-collaboration-caret",
  "@tiptap/extension-document",
  "@tiptap/extension-drag-handle-react",
  "@tiptap/extension-hard-break",
  "@tiptap/extension-heading",
  "@tiptap/extension-highlight",
  "@tiptap/extension-horizontal-rule",
  "@tiptap/extension-image",
  "@tiptap/extension-italic",
  "@tiptap/extension-link",
  "@tiptap/extension-list",
  "@tiptap/extension-paragraph",
  "@tiptap/extension-strike",
  "@tiptap/extension-table",
  "@tiptap/extension-text",
  "@tiptap/extension-underline",
  "@tiptap/extensions",
  "@tiptap/react",
  "@tiptap/suggestion",
  "marked",
  "lowlight",
  "@dagrejs/dagre",
  "pdfjs-dist",
  "zustand",
];

function sharedUiDependencies(): string[] {
  const read = (path: string) => JSON.parse(readFileSync(path, "utf8")) as Record<string, unknown>;
  const dependencies = Object.keys(
    (read(resolve(mistyUiDir, "desktop/package.json")).dependencies ?? {}) as Record<string, string>,
  );
  return dependencies
    .filter((name) => {
      if (name.startsWith("@misty-ui/")) return false;
      try {
        const main = read(resolve(mistyUiDir, "node_modules", name, "package.json")).main;
        return !(typeof main === "string" && main.endsWith(".css"));
      } catch {
        return false;
      }
    })
    .map((name) => `@misty-ui/desktop > ${name}`);
}

function publicAppEnv(env: NodeJS.ProcessEnv) {
  return Object.fromEntries(
    Object.entries(env)
      .filter(([key, value]) => key.startsWith("VITE_") && value !== undefined)
      .map(([key, value]) => [`import.meta.env.${key}`, JSON.stringify(value)]),
  );
}

// A file that only passes on what others export does nothing itself. Saying so lets the window load
// the parts it uses, instead of everything a feature offers.
function passOnlyWhatIsUsed(): Plugin {
  return {
    name: "misty-pass-only-what-is-used",
    apply: "build",
    enforce: "pre",
    transform(code, id) {
      const file = id.split("?")[0]!;
      if (!file.startsWith(resolve(desktop, "src")) || !/\.tsx?$/.test(file)) return;
      const left = code
        .replace(/\/\*[\s\S]*?\*\//g, "")
        .replace(/^\s*\/\/.*$/gm, "")
        .replace(/export\s+(?:type\s+)?(?:\{[^}]*\}|\*(?:\s+as\s+\w+)?)\s+from\s+"[^"]+";?/g, "");
      if (!left.trim()) return { code, map: null, moduleSideEffects: false };
    },
  };
}

function stopWhenStranded(): Plugin {
  const watch = (server: { close(): Promise<void> }) =>
    whenStranded(() => {
      void server.close().finally(() => process.exit(1));
      setTimeout(() => process.exit(1), 5_000).unref();
    });
  return {
    name: "misty-stop-when-stranded",
    configureServer: watch,
    configurePreviewServer: watch,
  };
}

function stripAssetSourceMaps(): Plugin {
  return {
    name: "misty-strip-asset-source-maps",
    apply: "build",
    generateBundle(_options, bundle) {
      for (const file of Object.values(bundle)) {
        if (file.type !== "asset" || !/\.m?js$/.test(file.fileName)) continue;
        const source =
          typeof file.source === "string" ? file.source : new TextDecoder().decode(file.source);
        const stripped = source.replace(/\n?\/\/# sourceMappingURL=\S+\s*$/, "\n");
        if (stripped !== source) file.source = stripped;
      }
    },
  };
}

function katexWoff2Only(): Plugin {
  return {
    name: "misty-katex-woff2-only",
    enforce: "pre",
    transform(code, id) {
      if (!/[\\/]katex[\\/]dist[\\/]katex(?:\.min)?\.css(?:$|\?)/.test(id)) return;
      return code.replace(/,url\(fonts\/[^)]+\.(?:woff|ttf)\) format\("(?:woff|truetype)"\)/g, "");
    },
  };
}

export default defineConfig(({ command, mode }) => {
  const env = process.env;
  if (
    !["desktop", "development", "production", "test"].includes(mode) ||
    (env.VITE_MISTY_TARGET?.trim() && env.VITE_MISTY_TARGET.trim().toLowerCase() !== "desktop")
  ) {
    throw new Error(
      "Misty only supports the desktop app target. Use npm run tauri dev or npm run build.",
    );
  }
  const tauriDevHost = env.TAURI_DEV_HOST;
  const desktopDevPort = Number(env.MISTY_DESKTOP_DEV_PORT ?? 5173);
  const frozen = env.MISTY_DEV_FROZEN === "1";
  const accountAPIProxyTarget = env.MISTY_ACCOUNT_API_PROXY_TARGET?.trim();
  const publicAPIUrl = (env.MISTY_PUBLIC_API_URL ?? env.VITE_MISTY_PUBLIC_API_URL)?.trim();
  const isDev =
    command === "serve" || mode.includes("dev") || process.env.NODE_ENV !== "production";
  const defaultPublicUrl = isDev ? "http://localhost:5174" : "";
  const publicUrl = (env.MISTY_PUBLIC_URL ?? env.VITE_MISTY_PUBLIC_URL)?.trim() || defaultPublicUrl;
  const appVersion = (
    JSON.parse(readFileSync(resolve(process.cwd(), "package.json"), "utf8")) as { version: string }
  ).version;

  return {
    root: desktop,
    publicDir: false,
    envDir: false,
    plugins: [
      katexWoff2Only(),
      react({ babel: { plugins: [["babel-plugin-react-compiler", { target: "19" }]] } }),
      tailwindcss(),
      stripAssetSourceMaps(),
      passOnlyWhatIsUsed(),
      stopWhenStranded(),
      recoverDeadPages(),
      thirdPartyLicensesPlugin({
        bundleName: "Desktop",
        packageManifests: [{ path: resolve(process.cwd(), "package.json"), bundle: "Desktop" }],
      }),
    ],
    define: {
      "import.meta.env.MISTY_SHELL_MACOS": JSON.stringify(
        ["darwin", "macos"].includes(process.env.TAURI_ENV_PLATFORM || process.platform),
      ),
      ...publicAppEnv(env),
      "import.meta.env.VITE_MISTY_PUBLIC_API_URL": JSON.stringify(publicAPIUrl ?? ""),
      "import.meta.env.VITE_MISTY_PUBLIC_URL": JSON.stringify(publicUrl ?? ""),
      "import.meta.env.MISTY_APP_VERSION": JSON.stringify(appVersion),
    },
    clearScreen: false,
    cacheDir: resolve(
      process.cwd(),
      "node_modules/.vite",
      command === "serve" ? `misty-${mode}-${desktopDevPort}` : `misty-${mode}`,
    ),
    optimizeDeps: {
      entries: ["index.html"],
      include: sharedUiDependencies(),
      exclude: ["@silvia-odwyer/photon", "@misty-ui/desktop", "@misty-ui/shared"],
    },
    resolve: {
      dedupe: SHARED_DEDUPE,
      alias: SHARED_ALIASES,
    },
    worker: {
      format: "es",
    },
    build: {
      outDir: resolve(process.cwd(), "dist"),
      emptyOutDir: true,
      rollupOptions: {
        input: {
          main: resolve(desktop, "index.html"),
        },
      },
      assetsInlineLimit: 0,
      sourcemap: false,
      chunkSizeWarningLimit: 6 * 1024,
    },
    server: {
      fs: {
        allow: [process.cwd(), mistyUiDir],
      },
      host: tauriDevHost ?? "127.0.0.1",
      port: desktopDevPort,
      strictPort: true,
      proxy: accountAPIProxyTarget
        ? {
            "/api": {
              target: accountAPIProxyTarget,
              changeOrigin: true,
            },
          }
        : undefined,
      watch: frozen
        ? null
        : {
            ignored: [
              resolve(import.meta.dirname, "../dist/**"),
              resolve(import.meta.dirname, "../mobile/**"),
              "**/target/**",
              "**/src-tauri/**",
              "**/release/**",
            ],
          },
      hmr: frozen
        ? false
        : tauriDevHost
          ? {
              protocol: "ws",
              host: tauriDevHost,
              port: desktopDevPort,
            }
          : undefined,
    },
  };
});
