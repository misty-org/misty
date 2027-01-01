declare namespace Bun {
  function file(path: string): {
    text(): Promise<string>;
    exists(): Promise<boolean>;
    stat(): Promise<{ mtimeMs: number }>;
    lastModified: number;
  };
  function sleep(ms: number): Promise<void>;
}
