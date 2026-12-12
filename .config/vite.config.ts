import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { recoverDeadPages } from "../tasks/dead_page_watchdog.ts";
import { whenStranded } from "../tasks/stranded.ts";

const nodeShims: Record<string, string> = {
  fs: "fs",
  "fs/promises": "fs_promises",
  path: "path",
  os: "os",
  util: "util",
  crypto: "crypto",
  buffer: "buffer",
  assert: "other",
  async_hooks: "other",
  child_process: "other",
  net: "other",
  string_decoder: "other",
};

function sharedUiDependencies(): string[] {
  const ui = resolve(process.cwd(), "node_modules/@misty/ui");
  const read = (path: string) => JSON.parse(readFileSync(path, "utf8")) as Record<string, unknown>;
  const dependencies = Object.keys(
    (read(resolve(ui, "package.json")).dependencies ?? {}) as Record<string, string>,
  );
  return dependencies
    .filter((name) => {
      try {
        const main = read(resolve(ui, "node_modules", name, "package.json")).main;
        return !(typeof main === "string" && main.endsWith(".css"));
      } catch {
        return false;
      }
    })
    .map((name) => `@misty/ui > ${name}`);
}

function publicAppEnv(env: NodeJS.ProcessEnv) {
  return Object.fromEntries(
    Object.entries(env)
      .filter(([key, value]) => key.startsWith("VITE_") && value !== undefined)
      .map(([key, value]) => [`import.meta.env.${key}`, JSON.stringify(value)]),
  );
}

function platformPage(isMobile: boolean): Plugin {
  const viewport = '<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover" />';
  const booting = " data-misty-booting>";
  return {
    name: "misty-platform-page",
    transformIndexHtml: {
      order: "pre",
      handler(html) {
        if (!isMobile) return html;
        if (!html.includes(viewport) || !html.includes(booting))
          throw new Error("index.html no longer has the markup the phone's page replaces.");
        return html
          .replace(
            viewport,
            '<meta name="viewport" content="width=device-width, initial-scale=1, maximum-scale=1, user-scalable=no, viewport-fit=cover" />',
          )
          .replace(booting, " data-mobile>");
      },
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
  const isMobile =
    mode === "mobile" || ["ios", "android"].includes(env.TAURI_ENV_PLATFORM ?? "");
  if (
    !["desktop", "mobile", "development", "production", "test"].includes(mode) ||
    (!isMobile &&
      env.VITE_MISTY_TARGET?.trim() &&
      env.VITE_MISTY_TARGET.trim().toLowerCase() !== "desktop")
  ) {
    throw new Error(
      "Misty only supports the desktop or mobile app target. Use npm run tauri dev, npm run dev:mobile, or npm run build.",
    );
  }
  const tauriDevHost = env.TAURI_DEV_HOST;
  const desktopDevPort = Number(
    isMobile ? (env.MISTY_MOBILE_DEV_PORT ?? 5175) : (env.MISTY_DESKTOP_DEV_PORT ?? 5173),
  );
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
    root: process.cwd(),
    publicDir: false,
    envDir: false,
    plugins: [
      katexWoff2Only(),
      react({ babel: { plugins: [["babel-plugin-react-compiler", { target: "19" }]] } }),
      tailwindcss(),
      stripAssetSourceMaps(),
      stopWhenStranded(),
      recoverDeadPages(),
      platformPage(isMobile),
    ],
    define: {
      "import.meta.env.MISTY_MOBILE": JSON.stringify(isMobile),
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
      exclude: ["@silvia-odwyer/photon", "@misty/ui"],
    },
    resolve: {
      dedupe: [
        "react",
        "react-dom",
        "lucide-react",
        "yjs",
        "y-protocols",
        "lib0",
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
      ],
      alias: [
        { find: "@", replacement: fileURLToPath(new URL("../src", import.meta.url)) },
        { find: /^@canvas-engine\//, replacement: `${fileURLToPath(new URL("../packages/canvas", import.meta.url))}/` },
        {
          find: /^@misty\/sdk$/,
          replacement: fileURLToPath(
            new URL("../../misty-sdk/packages/sdk/src/index.ts", import.meta.url),
          ),
        },
        {
          find: /^@misty\/sdk\/mcp-apps$/,
          replacement: fileURLToPath(
            new URL("../../misty-sdk/packages/sdk/src/mcp_apps.ts", import.meta.url),
          ),
        },
        {
          find: /^@misty\/sdk\/text\/tiptap$/,
          replacement: fileURLToPath(new URL("../../misty-sdk/packages/sdk/src/text/tiptap.ts", import.meta.url)),
        },
        {
          find: /^@misty\/sdk\/(text|canvas|table|timeline)$/,
          replacement: fileURLToPath(new URL("../../misty-sdk/packages/sdk/src/$1/index.ts", import.meta.url)),
        },
        ...Object.entries(nodeShims).map(([name, file]) => ({
          find: new RegExp(`^node:${name}$`),
          replacement: fileURLToPath(
            new URL(`../src/shared/platform/nodeShims/${file}.ts`, import.meta.url),
          ),
        })),
        {
          find: /^sharp$/,
          replacement: fileURLToPath(
            new URL("../src/shared/platform/nodeShims/sharp.ts", import.meta.url),
          ),
        },
        {
          find: /^\.\/report-html-template\.mjs$/,
          replacement: fileURLToPath(
            new URL("../src/shared/platform/nodeShims/midscene_report.ts", import.meta.url),
          ),
        },
        {
          find: /^@excalidraw\/mermaid-to-excalidraw$/,
          replacement: fileURLToPath(
            new URL("../src/shared/platform/nodeShims/mermaid_to_excalidraw.ts", import.meta.url),
          ),
        },
      ],
    },
    worker: {
      format: "es",
    },
    build: {
      outDir: resolve(process.cwd(), "dist"),
      emptyOutDir: true,
      rollupOptions: {
        input: {
          main: resolve(process.cwd(), "index.html"),
        },
      },
      assetsInlineLimit: 0,
      sourcemap: false,
      chunkSizeWarningLimit: 6 * 1024,
    },
    server: {
      fs: {
        allow: [
          process.cwd(),
          fileURLToPath(new URL("../../misty-ui", import.meta.url)),
          fileURLToPath(new URL("../../misty-sdk", import.meta.url)),
        ],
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
              "**/target/**",
              "**/src-tauri/**",
              "**/release/**",
              "**/mockups/**",
              resolve(import.meta.dirname, "../.impeccable/**"),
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
