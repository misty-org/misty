/**
 * Which files Misty never sends to an outside model, by name. `secret_files.rs` follows the same
 * rules and has the last word; both are tested against `secret_file_cases.json`.
 */

const SECRET_NAMES = new Set([
  ".flaskenv",
  ".npmrc",
  ".yarnrc.yml",
  ".netrc",
  "_netrc",
  ".pypirc",
  ".htpasswd",
  ".pgpass",
  "pgpass.conf",
  ".my.cnf",
  ".mylogin.cnf",
  ".dockercfg",
  ".boto",
  ".s3cfg",
  ".vault-token",
  ".vault_pass",
  ".terraformrc",
  "terraform.rc",
  "auth.json",
  "kubeconfig",
  "local.settings.json",
  "google-services.json",
  "googleservice-info.plist",
  "keystore.properties",
  "wp-config.php",
  "misty.db",
]);

const SECRET_STARTS = [
  ".env",
  ".dev.vars",
  ".secrets",
  "id_rsa",
  "id_dsa",
  "id_ecdsa",
  "id_ed25519",
];

const SECRET_ENDS = [
  ".env",
  ".pem",
  ".key",
  ".p8",
  ".p12",
  ".pfx",
  ".ppk",
  ".jks",
  ".keystore",
  ".kdb",
  ".kdbx",
  ".gpg",
  ".pgp",
  ".ovpn",
  ".secret",
  ".secrets",
  ".kubeconfig",
  ".tfvars",
  ".tfvars.json",
];

const SECRET_PARTS = ["credential", "private_key", "private-key", "firebase-adminsdk", ".tfstate"];

/** Words that mark a settings or data file as secret, though not a source file. */
const SECRET_WORDS = [
  "secret",
  "service-account",
  "service_account",
  "serviceaccount",
  "password",
  "passwd",
  "api_key",
  "api-key",
  "apikey",
  "access_token",
  "accesstoken",
];

const DATA_ENDS = [
  "json",
  "jsonc",
  "json5",
  "yaml",
  "yml",
  "toml",
  "ini",
  "cfg",
  "conf",
  "config",
  "properties",
  "plist",
  "xml",
  "txt",
  "csv",
  "db",
  "sqlite",
];

const SECRET_FOLDERS = new Set([".ssh", ".aws", ".gnupg", ".azure", ".kube", ".docker"]);
const COPY_ENDS = [".bak", ".backup", ".old", ".orig", ".save", ".copy", ".swp", "~"];

function isDataFile(name: string): boolean {
  const dot = name.lastIndexOf(".");
  return dot <= 0 || DATA_ENDS.includes(name.slice(dot + 1));
}

function isSecretName(name: string): boolean {
  return (
    SECRET_NAMES.has(name) ||
    SECRET_STARTS.some((start) => name.startsWith(start)) ||
    SECRET_ENDS.some((end) => name.endsWith(end)) ||
    SECRET_PARTS.some((part) => name.includes(part)) ||
    (isDataFile(name) && SECRET_WORDS.some((word) => name.includes(word)))
  );
}

export function isSensitiveFilePath(filePath: string): boolean {
  const parts = filePath.toLowerCase().split(/[\\/]/).filter(Boolean);
  let name = (parts.pop() ?? "").replace(/[ .]+$/, "");
  if (parts.some((folder) => SECRET_FOLDERS.has(folder))) return true;
  if (parts.some((folder, i) => folder === "gcloud" && parts[i - 1] === ".config")) return true;
  if (parts.some((folder) => folder === "secrets" || folder === ".secrets") && isDataFile(name))
    return true;
  for (;;) {
    if (isSecretName(name)) return true;
    const copy = COPY_ENDS.find((end) => name.endsWith(end) && name.length > end.length);
    if (!copy) return false;
    name = name.slice(0, -copy.length);
  }
}
