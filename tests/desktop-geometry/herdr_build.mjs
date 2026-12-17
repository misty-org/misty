// Build the actual Herdr page with in-memory session state. The fixture
// replaces access to the host, local files, workspace data and PTY transport.
import { fileURLToPath } from "node:url";
import { build } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

const path = (name) => fileURLToPath(new URL(name, import.meta.url));

export async function buildHerdrFixture({ pty = false } = {}) {
  const client = path(pty ? "./herdr_pty/terminal.mjs" : "./offline_herdr.tsx");
  const offline = {
    name: "offline-herdr",
    enforce: "pre",
    transform(source, id) {
      if (id.endsWith("/DesktopLayout/WorkspaceTabBar.tsx")) {
        return source.replace(
          /from "(?:@\/|\.\/)[^"]+"/g,
          'from "' + path("./offline_tabs.tsx") + '"',
        );
      }
    },
    resolveId(name, from) {
      if (pty && from?.includes("/context-panel/terminal/")) {
        if (name === "./TerminalView" || name === "./sessions") return;
        if (
          [
            "@tauri-apps/api/webview",
            "./terminal_api",
            "./links",
            "./local_links",
            "./TerminalFind",
            "./QuickPrompt",
            "./quick_commands",
            "./TerminalContextMenu",
            "./TerminalCopyMode",
            "./copy_mode",
          ].includes(name)
        )
          return client;
      }
      if (!from?.endsWith("/terminal/HerdrTerminal.tsx")) return;
      if (["./terminal_surface", "./terminal_live", "./herdr_launch_grid"].includes(name)) return;
      if (name.startsWith("./") || name.startsWith("@/")) return client;
    },
  };
  const result = await build({
    configFile: false,
    define: { "process.env.NODE_ENV": JSON.stringify("production") },
    logLevel: "error",
    plugins: [offline, react(), tailwindcss()],
    resolve: {
      dedupe: ["react", "react-dom"],
      alias: [
        ...(pty ? [{ find: /^@\/shared\/lib\/terminal\/xterm_loader$/, replacement: client }] : []),
        {
          find: /^@\/(?:features\/agents\/(?:context-panel\/project_api|engines\/engines_api)|features\/shortcuts|shared\/lib\/confirm_action)$/,
          replacement: client,
        },
        {
          find: /^@\/(?:features\/app-windows|shared\/lib\/device_setting|shared\/platform\/tauri|native\/runtime)$/,
          replacement: path("./offline_shell.ts"),
        },
        { find: "@", replacement: path("../../src") },
      ],
    },
    build: {
      write: false,
      minify: false,
      lib: { entry: path("./herdr.tsx"), name: "HerdrTest", formats: ["iife"] },
    },
  });
  const { output } = Array.isArray(result) ? result[0] : result;
  return {
    css: output.find((file) => file.fileName.endsWith(".css")).source,
    script: output.find((file) => file.type === "chunk").code,
  };
}
