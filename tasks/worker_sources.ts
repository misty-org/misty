// Read-only source audit. The default checks Git's actual release archive,
// so files in a developer checkout cannot make a missing release file pass.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  copyFileSync,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  renameSync,
  rmSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";

const checkout = fileURLToPath(new URL("../", import.meta.url));
const terminal = "packages/terminal-tui";
const host = "src-tauri";
const required = [
  "LICENSE",
  "NOTICE",
  "rust-toolchain.toml",
  "tasks/worker_sources.ts",
  "tasks/worker_bundle.ts",
  "tasks/agents_program.ts",
  "tasks/windows_workers.ts",
  "tasks/windows_conpty.ts",
  "tasks/tauri.ts",
  "tasks/dev_signing.ts",
  "tasks/dev_app_bundle.ts",
  "tasks/run_signed_desktop.ts",
  "tasks/run_windows_desktop.ts",
  "tasks/desktop_cache.ts",
  "tasks/desktop_licenses.ts",
  "tasks/replace_old_builds.ts",
  "tasks/stranded.ts",
  host + "/Cargo.toml",
  host + "/Cargo.lock",
  host + "/tauri.conf.json",
  host + "/tauri.macos.conf.json",
  host + "/tauri.windows.conf.json",
  host + "/build.rs",
  host + "/crates/agents/main.rs",
  host + "/crates/agents/tests/terminal_recovery.rs",
  host + "/packaging/README.md",
  host + "/crates/host/terminal_tui.rs",
  host + "/crates/protocol/conpty.rs",
  host + "/packaging/windows/conpty.json",
  terminal + "/Cargo.toml",
  terminal + "/Cargo.lock",
  terminal + "/src/main.rs",
  terminal + "/CHANGELOG.md",
  terminal + "/LICENSE",
];
// Cargo resolves the desktop workspace's other local manifests even when
// the requested binary is misty-agents. Include just their Rust sources.
const paths = [
  "LICENSE",
  "NOTICE",
  "rust-toolchain.toml",
  "tasks",
  "package.json",
  "packages/sdk/LICENSE",
  host + "/Cargo.toml",
  host + "/Cargo.lock",
  host + "/.cargo",
  host + "/crates",
  host + "/build.rs",
  host + "/packaging/README.md",
  host + "/packaging/windows",
  host + "/permissions",
  host + "/tauri.conf.json",
  host + "/tauri.macos.conf.json",
  host + "/tauri.windows.conf.json",
  host + "/src/lib.rs",
  host + "/src/main.rs",
  host + "/src/browser/input/tests/browser_native_input.rs",
  terminal,
  "harness/Cargo.toml",
  "harness/crates",
  ...["canvas", "docs", "sheets", "slides"].flatMap((name) => [
    "packages/" + name + "/LICENSE",
    "packages/" + name + "/NOTICE",
  ]),
  "packages/canvas/crates",
  ...["docs", "sheets", "slides"].flatMap((name) => [
    "packages/" + name + "/Cargo.toml",
    "packages/" + name + "/crates",
  ]),
];

function git(repo: string, args: string[]) {
  return execFileSync("git", args, {
    cwd: repo,
    encoding: "utf8",
    maxBuffer: 16 * 1024 * 1024,
    env: { ...process.env, GIT_OPTIONAL_LOCKS: "0", GIT_NO_LAZY_FETCH: "1" },
  });
}

export function exportWorkerSources(repo: string, source: string, target: string) {
  if (source === "--worktree") {
    const files = git(repo, [
      "ls-files",
      "--cached",
      "--others",
      "--exclude-standard",
      "-z",
      "--",
      ...paths,
    ]);
    for (const file of files.split("\0").filter(Boolean)) {
      const original = join(repo, file);
      const info = lstatSync(original, { throwIfNoEntry: false });
      if (!info) continue;
      if (!info.isFile()) throw new Error("Unexpected source entry " + file);
      const output = join(target, file);
      mkdirSync(dirname(output), { recursive: true });
      copyFileSync(original, output);
    }
    return "working tree (includes untracked sources)";
  }
  const commit = git(repo, [
    "rev-parse",
    "--verify",
    "--end-of-options",
    source + "^{commit}",
  ]).trim();
  const tree = git(repo, ["ls-tree", "-r", "-z", commit, "--", ...paths])
    .split("\0")
    .filter(Boolean);
  const files = tree.map((row) => {
    if (!/^100(644|755) blob /.test(row)) throw new Error("Unexpected source entry " + row);
    return row.slice(row.indexOf("\t") + 1);
  });
  const present = paths.filter((name) =>
    files.some((file) => file === name || file.startsWith(name + "/")),
  );
  if (!present.length) throw new Error("This commit contains no desktop worker sources.");
  const tar = join(dirname(target), "source.tar");
  git(repo, ["archive", "--format=tar", "--output=" + tar, commit, "--", ...present]);
  execFileSync("tar", ["-xf", tar, "-C", target]);
  return commit;
}

function metadata(root: string, manifest: string, binary: string) {
  const json = execFileSync(
    "cargo",
    [
      "metadata",
      "--no-deps",
      "--locked",
      "--offline",
      "--format-version",
      "1",
      "--manifest-path",
      manifest,
    ],
    {
      cwd: root,
      encoding: "utf8",
      maxBuffer: 8 * 1024 * 1024,
      env: {
        ...process.env,
        RUSTUP_AUTO_INSTALL: "0",
        CARGO_NET_OFFLINE: "true",
        CARGO_TARGET_DIR: join(root, "target"),
      },
    },
  );
  const packages: { targets: { kind: string[]; name: string; src_path: string }[] }[] =
    JSON.parse(json).packages;
  const entry = packages
    .flatMap((pkg) => pkg.targets)
    .find((item) => item.kind.includes("bin") && item.name === binary);
  if (!entry || !lstatSync(entry.src_path, { throwIfNoEntry: false })?.isFile())
    throw new Error("Missing Cargo binary target " + binary);
}

function sourceFiles(root: string) {
  return readdirSync(root, { recursive: true, encoding: "utf8", withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => relative(root, join(entry.parentPath, entry.name)).split(sep).join("/"))
    .sort();
}

// These local desktop Cargo dependencies embed font files at compile time.
// A worker-only build does not compile the UI crates, so an ignored font
// could otherwise go unnoticed until the installer build.
function checkEmbeddedFonts(root: string, present: Set<string>) {
  const fonts = new Set<string>();
  const shared = ["Carlito", "Liberation"];
  for (const [workspace, crate, source, licenses] of [
    ["canvas", "oc-model", "fonts.rs", ["Geist", "Noto"]],
    ["docs", "casual-doc-layout", "fonts.rs", [...shared, "NotoEmoji", "NotoSansSymbols2"]],
    ["sheets", "casual-calc-text", "faces.rs", shared],
    ["slides", "casual-slide-text", "faces.rs", [...shared, "NotoArabic"]],
  ] as const) {
    const pkg = "packages/" + workspace;
    const base = pkg + "/crates/" + crate;
    const prefix = base + "/fonts/" + (workspace === "canvas" ? "OFL-" : "LICENSES/OFL-1.1-");
    const notices = licenses.map((name) => prefix + name + ".txt");
    for (const file of [pkg + "/LICENSE", pkg + "/NOTICE", ...notices])
      if (!present.has(file) || !lstatSync(join(root, file)).size)
        throw new Error("Missing desktop source notice " + file);
    const path = base + "/src/" + source;
    const code = readFileSync(join(root, path), "utf8");
    const names = code.matchAll(/(?:include_bytes!\(\s*"\.\.\/fonts\/|face!\(\s*")([^"]+\.ttf)"/g);
    for (const [, name] of names) {
      const file = base + "/fonts/" + name;
      if (!present.has(file) || !lstatSync(join(root, file)).size)
        throw new Error(path + " requires " + file);
      fonts.add(file);
    }
  }
  return fonts.size;
}

// Compare the actual Git archive, including export-ignore rules, against
// the same inputs used in a working-tree build. Never update the index.
export function workerInventory(source = "HEAD", repo = checkout) {
  if (source === "--worktree") throw new Error("Inventory requires a Git release revision.");
  const tmp = mkdtempSync(join(tmpdir(), "misty-worker-inventory-"));
  try {
    const archive = join(tmp, "archive");
    const local = join(tmp, "local");
    mkdirSync(archive);
    mkdirSync(local);
    const revision = exportWorkerSources(repo, source, archive);
    exportWorkerSources(repo, "--worktree", local);
    const actual = new Set(sourceFiles(archive));
    const expected = new Set(sourceFiles(local));
    const missing = [...expected].filter((name) => !actual.has(name));
    const extra = [...actual].filter((name) => !expected.has(name));
    const changed = [...expected].filter(
      (name) =>
        actual.has(name) &&
        !readFileSync(join(archive, name)).equals(readFileSync(join(local, name))),
    );
    const ignored = git(repo, [
      "ls-files",
      "--others",
      "--ignored",
      "--exclude-standard",
      "-z",
      "--",
      ...paths,
      ":(exclude,glob)**/target/**",
      ":(exclude,glob)**/node_modules/**",
      ":(exclude,glob)**/.build/**",
      ":(exclude)src-tauri/permissions/autogenerated",
    ])
      .split("\0")
      .filter((name) => name && !name.endsWith(".DS_Store"))
      .sort();
    const validate = (root: string) => {
      try {
        return checkWorkerSources(root);
      } catch (error) {
        return { error: error instanceof Error ? error.message : String(error) };
      }
    };
    const release = validate(archive);
    const worktree = validate(local);
    const matches =
      !("error" in release || "error" in worktree) &&
      !missing.length &&
      !changed.length &&
      !extra.length;
    return { revision, matches, release, worktree, missing, changed, extra, ignored };
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
}

export function checkWorkerSources(root: string) {
  const files = sourceFiles(root);
  const present = new Set(files);
  const missing = required.filter((file) => !present.has(file));
  if (missing.length) throw new Error("Missing release sources:\n" + missing.join("\n"));
  // The desktop license plugin reads these directly during release
  // bundling. Cargo can still succeed when a source notice was omitted.
  for (const file of ["NOTICE", "LICENSE", "packages/sdk/LICENSE", terminal + "/LICENSE"]) {
    if (!present.has(file) || !readFileSync(join(root, file), "utf8").trim())
      throw new Error("Missing desktop source notice " + file);
  }
  const embeddedFonts = checkEmbeddedFonts(root, present);
  const config = JSON.parse(readFileSync(join(root, host, "tauri.conf.json"), "utf8"));
  for (const suffix of ["", ".macos", ".windows"]) {
    const override = suffix
      ? JSON.parse(readFileSync(join(root, host, "tauri" + suffix + ".conf.json"), "utf8"))
      : {};
    const build = { ...config.build, ...override.build };
    const bundle = { ...config.bundle, ...override.bundle };
    if (build.beforeBundleCommand !== "node tasks/worker_bundle.ts")
      throw new Error("Missing desktop worker preflight in tauri" + suffix + ".conf.json");
    for (const name of ["misty-agents", "misty-tui"]) {
      if (!bundle.externalBin?.includes("target/workers/" + name))
        throw new Error("Missing Tauri externalBin " + name + " in tauri" + suffix + ".conf.json");
    }
  }
  // Both crates must lock Herdr's same PTY and VT fork. A missing
  // patch can silently turn one of them back into a registry dependency.
  const pins = new Set<string>();
  for (const crate of [host, terminal]) {
    const lock = readFileSync(join(root, crate, "Cargo.lock"), "utf8");
    for (const dependency of ["ghostty-vt", "portable-pty"]) {
      const entry = lock
        .split("[[package]]")
        .find((block) => block.trimStart().startsWith('name = "' + dependency + '"'));
      const pin = entry?.match(
        /source = "git\+https:\/\/github\.com\/herdrdev\/herdr\?rev=([0-9a-f]{40})#\1"/,
      );
      if (!pin) throw new Error("Unpinned " + dependency + " in " + crate);
      pins.add(pin[1]);
    }
  }
  if (pins.size !== 1) throw new Error("Worker Herdr revisions differ");
  let includes = 0;
  let modules = 0;
  const digest = createHash("sha256");
  const sourceDigest = createHash("sha256");
  const workerFiles = files.filter(
    (file) =>
      file.startsWith(terminal + "/") ||
      file.startsWith(host + "/crates/") ||
      required.includes(file),
  );
  const workers = new Set(workerFiles);
  for (const file of files) {
    const bytes = readFileSync(join(root, file));
    const hash = createHash("sha256").update(bytes).digest();
    sourceDigest.update(file).update("\0").update(hash);
    if (!workers.has(file)) continue;
    digest.update(file).update("\0").update(hash);
    if (!file.endsWith(".rs")) continue;
    const code = bytes.toString("utf8");
    for (const match of code.matchAll(/#\[path\s*=\s*"([^"]+)"\]/g)) {
      const path = relative(root, resolve(root, dirname(file), match[1]))
        .split(sep)
        .join("/");
      if (!present.has(path)) throw new Error(file + " requires " + path);
      modules++;
    }
    // Ordinary modules live in a child directory. A crate root, a test
    // target or a file imported with #[path] can use sibling modules.
    const parent = file.slice(0, file.lastIndexOf("/"));
    const stem = file.slice(0, -3);
    for (const match of code.matchAll(/^(?:pub(?:\([^)]*\))? )?mod (\w+);/gm)) {
      if (/#\[path\s*=\s*"[^"]+"\]\s*$/.test(code.slice(0, match.index))) continue;
      const found = [parent, stem].some(
        (dir) =>
          present.has(dir + "/" + match[1] + ".rs") ||
          present.has(dir + "/" + match[1] + "/mod.rs"),
      );
      if (!found) throw new Error(file + " requires module " + match[1]);
      modules++;
    }
    for (const match of code.matchAll(/\binclude(?:_str|_bytes)?!\(\s*"([^"]+)"/g)) {
      const name = relative(root, resolve(root, dirname(file), match[1]))
        .split(sep)
        .join("/");
      if (!present.has(name)) throw new Error(file + " requires " + name);
      includes++;
    }
    if (file.startsWith(terminal + "/"))
      for (const match of code.matchAll(
        /include_str!\(concat!\(\s*env!\("CARGO_MANIFEST_DIR"\),\s*"([^"]+)"/g,
      )) {
        if (!present.has(terminal + match[1]))
          throw new Error(file + " requires " + terminal + match[1]);
        includes++;
      }
  }
  const resources = JSON.parse(
    readFileSync(join(root, host, "packaging/windows/conpty.json"), "utf8"),
  );
  for (const notice of resources.notices) {
    const bytes = readFileSync(join(root, host, notice.source));
    if (createHash("sha256").update(bytes).digest("hex") !== notice.sha256)
      throw new Error("Missing or invalid resource " + notice.source);
  }
  metadata(root, host + "/Cargo.toml", "misty-agents");
  metadata(root, terminal + "/Cargo.toml", "misty-tui");
  return {
    sourceFiles: files.length,
    embeddedFonts,
    sourceSha256: sourceDigest.digest("hex"),
    files: workerFiles.length,
    terminal: files.filter((file) => file.startsWith(terminal + "/")).length,
    includes,
    modules,
    herdr: [...pins][0],
    sha256: digest.digest("hex"),
  };
}

export function auditWorkers(source = "HEAD", repo = checkout, output?: string) {
  // The destination must be new. Even an empty existing directory may
  // belong to somebody else. Never overwrite, merge with or clean it.
  const temporary = mkdtempSync(
    join(output ? dirname(resolve(output)) : tmpdir(), "misty-worker-sources-"),
  );
  try {
    const root = join(temporary, "source");
    mkdirSync(root);
    const revision = exportWorkerSources(repo, source, root);
    const report = { revision, ...checkWorkerSources(root) };
    if (output) {
      const destination = resolve(output);
      mkdirSync(destination, { mode: 0o700 });
      try {
        for (const entry of readdirSync(root)) {
          renameSync(join(root, entry), join(destination, entry));
        }
      } catch (error) {
        rmSync(destination, { recursive: true, force: true });
        throw error;
      }
    }
    return report;
  } finally {
    rmSync(temporary, { recursive: true, force: true });
  }
}

if (import.meta.main) {
  try {
    const [source, option, output, ...extra] = process.argv.slice(2);
    if (option === "--inventory" && !output) {
      const report = workerInventory(source);
      console.log(JSON.stringify(report, null, 2));
      if (!report.matches) process.exitCode = 1;
    } else if (
      extra.length ||
      (option !== undefined && (option !== "--export" || !output)) ||
      source === "--export"
    ) {
      throw new Error(
        "Usage: node tasks/worker_sources.ts [HEAD|REVISION|--worktree] [--export NEW_DIRECTORY | --inventory]",
      );
    } else {
      console.log(JSON.stringify(auditWorkers(source, checkout, output), null, 2));
    }
  } catch (error) {
    console.error(error instanceof Error ? error.message : error);
    process.exitCode = 1;
  }
}
