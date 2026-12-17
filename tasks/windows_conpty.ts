// Pinned Microsoft ConPTY payload and notice digests from Herdr fc0f99a5.
// Equivalent to scripts/package_windows_conpty.py for Tauri's resource map.
// Use only an explicitly supplied package, never a network installer.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { lstatSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { agentsBuilds } from "./agents_program.ts";
import { checkWindowsImage, windowsArm, windowsX64 } from "./windows_workers.ts";

const desktop = fileURLToPath(new URL("../src-tauri", import.meta.url));
type Payload = { source: string; destination: string; sha256: string; pe_machine?: string };
type Manifest = {
  package: { id: string; version: string; sha256: string };
  bundles: { x86_64: { files: Payload[] } };
  notices: Payload[];
};

function verify(bytes: Buffer, expected: string, name: string) {
  if (createHash("sha256").update(bytes).digest("hex") !== expected)
    throw new Error("Wrong SHA-256 for " + name);
}

function verifySignatures(archive: string, paths: string[]) {
  execFileSync("dotnet", ["nuget", "verify", "--all", archive], { stdio: "inherit" });
  for (const path of paths) {
    execFileSync(
      "powershell.exe",
      [
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        "$s = Get-AuthenticodeSignature -LiteralPath $env:MISTY_VERIFY_IMAGE; if ($s.Status -ne 'Valid' -or $s.SignerCertificate.Subject -notlike '*Microsoft Corporation*') { throw 'Invalid Microsoft signature' }",
      ],
      { env: { ...process.env, MISTY_VERIFY_IMAGE: path }, stdio: "inherit" },
    );
  }
}

// Keep the source names per invocation. A fallback build cannot accidentally
// pick up resources from a previous build in a shared target directory.
export async function windowsResources(
  args: string[],
  archive = process.env.MISTY_WINDOWS_CONPTY_PACKAGE,
  tauri = desktop,
) {
  if (
    !archive ||
    !["build", "bundle", "dev"].includes(args[0]) ||
    args.includes("--help") ||
    args.includes("-h") ||
    agentsBuilds(args).bundle !== windowsX64
  )
    return { args, cleanup: () => {} };
  const manifest: Manifest = JSON.parse(
    readFileSync(join(tauri, "packaging/windows/conpty.json"), "utf8"),
  );
  const packagePath = resolve(archive);
  if (!lstatSync(packagePath).isFile()) throw new Error("Expected a local ConPTY package");
  const bytes = readFileSync(packagePath);
  verify(bytes, manifest.package.sha256, manifest.package.id);
  const { default: JSZip } = await import("jszip");
  const zip = await JSZip.loadAsync(bytes);
  const workers = join(tauri, "target", "workers");
  mkdirSync(workers, { recursive: true });
  const source = mkdtempSync(join(workers, "conpty-"));
  const cleanup = () => rmSync(source, { recursive: true, force: true });
  try {
    const resources: Record<string, string> = {};
    const files: Record<string, string> = {};
    const images: string[] = [];
    function stage(destination: string, data: Buffer) {
      const path = join(source, destination);
      mkdirSync(dirname(path), { recursive: true });
      writeFileSync(path, data, { flag: "wx" });
      resources[path] = destination;
      return path;
    }
    for (const entry of manifest.bundles.x86_64.files) {
      const data = await zip.file(entry.source)?.async("nodebuffer");
      if (!data) throw new Error("Missing ConPTY resource " + entry.source);
      verify(data, entry.sha256, entry.source);
      const path = stage(entry.destination, data);
      checkWindowsImage(path, entry.pe_machine === "0xaa64" ? windowsArm : windowsX64);
      files[entry.destination] = entry.sha256;
      images.push(path);
    }
    for (const entry of manifest.notices) {
      const data = readFileSync(join(tauri, entry.source));
      verify(data, entry.sha256, entry.source);
      stage(entry.destination, data);
    }
    if (process.platform === "win32") verifySignatures(packagePath, images);
    stage(
      "conpty/herdr-conpty.json",
      Buffer.from(
        JSON.stringify(
          {
            schema_version: 1,
            package: manifest.package.id,
            version: manifest.package.version,
            architecture: "x86_64",
            files,
          },
          null,
          2,
        ) + "\n",
      ),
    );
    const at = args.includes("--") ? args.indexOf("--") : args.length;
    return {
      args: [
        ...args.slice(0, at),
        "--config",
        JSON.stringify({ bundle: { resources } }),
        ...args.slice(at),
      ],
      cleanup,
    };
  } catch (error) {
    cleanup();
    throw error;
  }
}
