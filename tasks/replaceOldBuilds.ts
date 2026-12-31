import { createHash } from "node:crypto";
import { existsSync, lstatSync, readdirSync, readFileSync, rmSync, statSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { maintainDesktopCache } from "./desktopCache.ts";

const RECENT_MS = 10 * 60 * 1000;
const MATCH_MS = 15 * 60 * 1000;
// Incremental macOS builds with `split-debuginfo = "unpacked"` emit ~256 `.rcgu.o` files
// per crate rebuild and never delete earlier generations. Keep files within 2 minutes of a
// crate's newest `.rcgu.o` so lldb retains debug info for the latest build, and prune older ones.
const RCGU_GENERATION_MS = 2 * 60 * 1000;

interface Unit {
  dir: string;
  pkg: string;
  hash: string;
  crate: string;
  mtime: number;
  fields: unknown[];
  deps: string[];
}

const mtimeOf = (path: string) => {
  try {
    return statSync(path).mtimeMs;
  } catch {
    return 0;
  }
};

const listOf = (path: string) => {
  try {
    return readdirSync(path);
  } catch {
    return [];
  }
};

function series(
  profile: string,
  dir: string,
  crate: string,
  pkg: string,
  hash: string,
): string | null {
  const candidates = [join(profile, "deps", `${crate}-${hash}.d`)];
  for (const file of listOf(join(profile, "build", dir))) {
    if (file.endsWith(".d")) candidates.push(join(profile, "build", dir, file));
  }
  for (const path of candidates) {
    let text = "";
    try {
      text = readFileSync(path, "utf8");
    } catch {
      continue;
    }
    const name = pkg.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    const found = new RegExp(`[/\\\\]${name}-(\\d+)\\.(\\d+)\\.(\\d+)[^/\\\\]*[/\\\\]`).exec(text);
    if (!found) return "local";
    const [, major, minor, patch] = found;
    if (major !== "0") return major;
    return minor !== "0" ? `0.${minor}` : `0.0.${patch}`;
  }
  return null;
}

function unitsIn(profile: string) {
  const units = new Map<string, Unit>();
  const byFingerprint = new Map<string, string>();
  const plain = new Map<string, string>();
  const root = join(profile, ".fingerprint");
  for (const dir of listOf(root)) {
    const split = dir.lastIndexOf("-");
    if (split <= 0) continue;
    const files = listOf(join(root, dir));
    for (const file of files) {
      if (file.includes(".") || file.startsWith("dep-")) continue;
      let hex = "";
      try {
        hex = readFileSync(join(root, dir, file), "utf8").trim();
      } catch {}
      if (!/^[0-9a-f]{16}$/.test(hex)) continue;
      const bytes = hex.match(/../g) ?? [];
      byFingerprint.set(BigInt(`0x${bytes.reverse().join("")}`).toString(), dir);
      if (!files.includes(`${file}.json`)) plain.set(dir, `${dir.slice(0, split)}/${file}`);
    }
    const records = files.filter((file) => file.endsWith(".json"));
    if (records.length !== 1) continue;
    const record = records[0];
    let parsed: Record<string, unknown>;
    try {
      parsed = JSON.parse(
        readFileSync(join(root, dir, record), "utf8").replace(
          /([[,:]\s*)(\d{16,})(?=\s*[,\]}])/g,
          '$1"$2"',
        ),
      );
    } catch {
      continue;
    }
    const kind = record.slice(0, -".json".length);
    const deps = Array.isArray(parsed.deps) ? parsed.deps : [];
    const pkg = dir.slice(0, split);
    const hash = dir.slice(split + 1);
    const crate = kind.startsWith("build-script-")
      ? "build_script_build"
      : kind.replace(/^(test-)?(lib|bin|example|bench|integration-test)-/, "").replaceAll("-", "_");
    const version = kind.startsWith("run-build-script-")
      ? "run"
      : series(profile, dir, crate, pkg, hash);
    if (version === null) continue;
    units.set(dir, {
      dir,
      pkg,
      hash,
      crate,
      mtime: mtimeOf(join(root, dir, record)),
      fields: [
        pkg,
        version,
        kind,
        parsed.features,
        parsed.profile,
        parsed.rustflags,
        parsed.compile_kind,
        parsed.config,
      ],
      deps: deps.map((dep) => (Array.isArray(dep) ? String(dep[3]) : "")),
    });
  }
  return { units, byFingerprint, plain };
}

function identities(
  units: Map<string, Unit>,
  byFingerprint: Map<string, string>,
  plain: Map<string, string>,
) {
  const known = new Map<string, string | null>();
  const identity = (dir: string): string | null => {
    if (known.has(dir)) return known.get(dir) ?? null;
    known.set(dir, null);
    const unit = units.get(dir);
    if (!unit) {
      const name = plain.get(dir);
      known.set(dir, name ?? null);
      return name ?? null;
    }
    const deps: string[] = [];
    for (const fingerprint of unit.deps) {
      const target = byFingerprint.get(fingerprint);
      const found = target ? identity(target) : null;
      if (!found) return null;
      deps.push(found);
    }
    const id = createHash("sha256")
      .update(JSON.stringify([unit.fields, deps.sort()]))
      .digest("hex");
    known.set(dir, id);
    return id;
  };
  for (const dir of units.keys()) identity(dir);
  return known;
}

function replaceIn(profile: string, now: number, remove: (path: string) => void) {
  const { units, byFingerprint, plain } = unitsIn(profile);
  const known = identities(units, byFingerprint, plain);
  const groups = new Map<string, Unit[]>();
  for (const unit of units.values()) {
    const id = known.get(unit.dir);
    if (!id) continue;
    groups.set(id, [...(groups.get(id) ?? []), unit]);
  }
  const kept: Unit[] = [];
  const old: Unit[] = [];
  for (const group of groups.values()) {
    group.sort((a, b) => b.mtime - a.mtime);
    kept.push(group[0]);
    for (const unit of group.slice(1)) {
      if (now - unit.mtime > RECENT_MS) old.push(unit);
      else kept.push(unit);
    }
  }
  for (const unit of units.values()) {
    if (!known.get(unit.dir)) kept.push(unit);
  }
  const oldHashes = new Set(old.map((unit) => unit.hash));
  for (const unit of old) {
    remove(join(profile, ".fingerprint", unit.dir));
    remove(join(profile, "build", unit.dir));
  }
  const liveHashes = new Set(
    listOf(join(profile, ".fingerprint"))
      .map((dir) => {
        const split = dir.lastIndexOf("-");
        return split > 0 ? dir.slice(split + 1) : "";
      })
      .filter((hash) => /^[0-9a-f]{16}$/.test(hash) && !oldHashes.has(hash)),
  );
  const deps = join(profile, "deps");
  const rcguGroups = new Map<string, { file: string; mtime: number }[]>();
  const depsFiles = listOf(deps);
  const depsFileSet = new Set(depsFiles);
  for (const file of depsFiles) {
    if (file === "libmisty_lib.a") {
      remove(join(deps, file));
      continue;
    }
    const match = /-([0-9a-f]{16})(?:\.|$)/.exec(file);
    let removed = false;
    if (match) {
      const hash = match[1];
      if (oldHashes.has(hash)) {
        remove(join(deps, file));
        removed = true;
      } else if (
        liveHashes.size > 0 &&
        !liveHashes.has(hash) &&
        now - mtimeOf(join(deps, file)) > RECENT_MS
      ) {
        remove(join(deps, file));
        removed = true;
      }
    }
    if (!removed && file.endsWith(".rcgu.o")) {
      const dot = file.indexOf(".");
      if (dot > 0) {
        const prefix = file.slice(0, dot);
        const list = rcguGroups.get(prefix) ?? [];
        list.push({ file, mtime: mtimeOf(join(deps, file)) });
        rcguGroups.set(prefix, list);
      }
    }
  }
  for (const [prefix, entries] of rcguGroups) {
    const hashed = /-[0-9a-f]{16}$/.test(prefix);
    const hasUnhashedOutput =
      !hashed &&
      (depsFileSet.has(`lib${prefix}.dylib`) ||
        depsFileSet.has(`lib${prefix}.so`) ||
        depsFileSet.has(`${prefix}.dll`));
    let newest = 0;
    for (const entry of entries) {
      if (entry.mtime > newest) newest = entry.mtime;
    }
    for (const entry of entries) {
      if (now - entry.mtime <= RECENT_MS) continue;
      if ((!hashed && !hasUnhashedOutput) || newest - entry.mtime > RCGU_GENERATION_MS) {
        remove(join(deps, entry.file));
      }
    }
  }
  const staleStaticLib = join(profile, "libmisty_lib.a");
  if (existsSync(staleStaticLib)) remove(staleStaticLib);
  const buildDir = join(profile, "build");
  if (liveHashes.size > 0) {
    for (const dir of listOf(buildDir)) {
      const split = dir.lastIndexOf("-");
      const hash = split > 0 ? dir.slice(split + 1) : "";
      if (
        /^[0-9a-f]{16}$/.test(hash) &&
        !liveHashes.has(hash) &&
        now - mtimeOf(join(buildDir, dir)) > RECENT_MS
      ) {
        remove(join(buildDir, dir));
      }
    }
  }
  const incremental = join(profile, "incremental");
  for (const dir of listOf(incremental)) {
    const path = join(incremental, dir);
    const when = mtimeOf(path);
    if (lstatSync(path, { throwIfNoEntry: false })?.isDirectory()) {
      pruneIncrementalSessions(path, remove);
    }
    if (now - when <= RECENT_MS) continue;
    const crate = dir.slice(0, dir.lastIndexOf("-"));
    let closest: { unit: Unit; live: boolean } | null = null;
    let gap = MATCH_MS;
    for (const [list, live] of [
      [kept, true],
      [old, false],
    ] as const) {
      for (const unit of list) {
        if (unit.crate !== crate) continue;
        const distance = Math.abs(unit.mtime - when);
        if (distance < gap) {
          gap = distance;
          closest = { unit, live };
        }
      }
    }
    if (!closest?.live) remove(path);
  }
}

const erase = (path: string) => rmSync(path, { recursive: true, force: true });

function pruneIncrementalSessions(
  crateDir: string,
  remove: (path: string) => void,
) {
  const entries = listOf(crateDir);
  const completed: { name: string; mtime: number }[] = [];
  for (const name of entries) {
    if (!name.startsWith("s-") || name.endsWith(".lock") || name.endsWith("-working")) continue;
    const full = join(crateDir, name);
    if (!lstatSync(full, { throwIfNoEntry: false })?.isDirectory()) continue;
    completed.push({ name, mtime: mtimeOf(full) });
  }
  if (completed.length <= 1) return;
  completed.sort((a, b) => b.mtime - a.mtime);
  for (const stale of completed.slice(1)) {
    remove(join(crateDir, stale.name));
    const lockBase = stale.name.slice(0, stale.name.lastIndexOf("-"));
    if (lockBase.startsWith("s-")) {
      const lock = join(crateDir, `${lockBase}.lock`);
      if (existsSync(lock)) remove(lock);
    }
  }
}

export function replaceOldBuilds(
  target: string,
  now = Date.now(),
  remove: (path: string) => void = erase,
) {
  if (!lstatSync(target, { throwIfNoEntry: false })?.isDirectory()) return;
  for (const entry of listOf(target)) {
    const path = join(target, entry);
    if (!lstatSync(path, { throwIfNoEntry: false })?.isDirectory()) continue;
    if (entry === "debug" && process.platform === "darwin" && remove === erase) {
      maintainDesktopCache(target, () => replaceIn(path, now, remove));
    } else if (existsSync(join(path, ".fingerprint"))) replaceIn(path, now, remove);
    else
      for (const inner of listOf(path)) {
        if (!lstatSync(join(path, inner), { throwIfNoEntry: false })?.isDirectory()) continue;
        if (existsSync(join(path, inner, ".fingerprint")))
          replaceIn(join(path, inner), now, remove);
      }
  }
}

if (import.meta.main) {
  const target = fileURLToPath(new URL("../desktop/src-tauri/target", import.meta.url));
  if (process.argv.includes("--desktop-cache")) {
    maintainDesktopCache(target, () => replaceIn(join(target, "debug"), Date.now(), erase));
  } else {
    replaceOldBuilds(target);
  }
}
