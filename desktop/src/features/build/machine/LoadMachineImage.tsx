import { useState } from "react";
import { Button, Field, Input, notify, RowGroupSection } from "@misty-ui/desktop";
import { loadMachineImage } from "@misty/agent-kit/build/machines";
import { errorText } from "@shared/lib/format";

/** Development builds only: uses a system image from a file, so it can be tried before it is published. */
export function LoadMachineImage() {
  const [path, setPath] = useState("");
  const [sha256, setSha256] = useState("");
  const [problem, setProblem] = useState("");
  const [busy, setBusy] = useState(false);
  const hash = sha256.trim().toLowerCase();
  const load = async () => {
    setBusy(true);
    setProblem("");
    try {
      const { name } = await loadMachineImage(path.trim(), hash);
      notify({ message: `${name} is loaded. New computers start from it.` });
    } catch (error) {
      setProblem(errorText(error));
    } finally {
      setBusy(false);
    }
  };
  return (
    <RowGroupSection
      title="Load an image from a file"
      description="Only in development builds. The file is used when its SHA-256 matches."
    >
      <div className="grid gap-2 px-3 py-2">
        <Field label="File">
          <Input
            value={path}
            placeholder="/path/to/image.tar.zst"
            spellCheck={false}
            onChange={(event) => setPath(event.target.value)}
          />
        </Field>
        <Field label="SHA-256" error={problem}>
          <Input
            value={sha256}
            spellCheck={false}
            onChange={(event) => {
              setSha256(event.target.value);
              setProblem("");
            }}
          />
        </Field>
        <div className="flex">
          <Button
            size="sm"
            disabled={busy || !path.trim() || !/^[0-9a-f]{64}$/.test(hash)}
            onClick={() => void load()}
          >
            Load
          </Button>
        </div>
      </div>
    </RowGroupSection>
  );
}
