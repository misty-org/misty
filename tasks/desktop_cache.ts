import { execFileSync, spawnSync } from "node:child_process";
import { closeSync, constants, lstatSync, openSync, readFileSync, rmSync } from "node:fs";
import { join } from "node:path";

const budgetKiB = 16 * 1024 * 1024;
const directory = (path: string) => lstatSync(path, { throwIfNoEntry: false })?.isDirectory();

// Cargo 1.96 holds these locks during desktop builds. flock belongs to the open
// file description, so Node keeps the locks until it closes the inherited fds.
function withCargoLocks(profile: string, work: () => void) {
  const fds: number[] = [];
  try {
    for (const name of [".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock"]) {
      const path = join(profile, name);
      if (!lstatSync(path, { throwIfNoEntry: false })?.isFile()) return;
      fds.push(openSync(path, constants.O_RDWR | constants.O_NOFOLLOW));
    }
    const lock = spawnSync(
      "python3",
      [
        "-I",
        "-c",
        "import fcntl\nfor fd in range(3, 6): fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)",
      ],
      { stdio: ["ignore", "ignore", "ignore", ...fds] },
    );
    if (lock.error) throw lock.error;
    if (lock.status === 0) work();
  } finally {
    for (const fd of fds) closeSync(fd);
  }
}

function sizeKiB(paths: string[]) {
  const present = paths.filter(directory);
  if (!present.length) return 0;
  // One du invocation counts hard-linked object files only once.
  return execFileSync("du", ["-sk", ...present], { encoding: "utf8" })
    .trim()
    .split("\n")
    .reduce((sum, line) => sum + Number.parseInt(line, 10), 0);
}

export function maintainDesktopCache(
  target: string,
  trimDuplicates?: () => void,
  limit = budgetKiB,
) {
  const profile = join(target, "debug");
  const tag = join(target, "CACHEDIR.TAG");
  if (
    !directory(target) ||
    !directory(profile) ||
    !lstatSync(tag, { throwIfNoEntry: false })?.isFile()
  )
    return;
  if (!readFileSync(tag, "utf8").startsWith("Signature: 8a477f597d28d172789f06886806bc55")) return;

  withCargoLocks(profile, () => {
    const paths = ["incremental", "deps", "build", ".fingerprint"].map((name) =>
      join(profile, name),
    );
    if (paths.some((path) => lstatSync(path, { throwIfNoEntry: false })?.isSymbolicLink())) return;
    trimDuplicates?.();
    if (sizeKiB(paths) <= limit) return;

    // Preserve the app bundle, host, binaries and Cargo locks. Only discard the
    // dependency cache when dropping incremental state alone isn't sufficient.
    const clear = (path: string) => rmSync(path, { recursive: true, force: true });
    clear(paths[0]);
    if (sizeKiB(paths.slice(1)) > limit) {
      paths.slice(1).forEach(clear);
      console.info("Cleared oversized desktop dependency and incremental caches.");
    } else {
      console.info("Cleared oversized desktop incremental cache.");
    }
  });
}
