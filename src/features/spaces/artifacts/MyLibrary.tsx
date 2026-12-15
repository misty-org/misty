import { useState } from "react";
import { Download, Library, Upload } from "lucide-react";
import {
  Button,
  ChoiceGroup,
  EmptyState,
  ErrorState,
  FramedBar,
  FramedPage,
  IconButton,
  ListRow,
  PaneLoading,
  SearchField,
  Text,
  notify,
} from "@misty/ui";
import { assertStableAPISession, readAPISessionGeneration } from "@/api/client";
import { pickFile } from "@/shared/lib/file_pick";
import { formatBytes } from "@/shared/lib/format";
import { artifactKind, artifactKindIcons } from "./artifact_kinds";
import type { Artifact } from "./artifact_types";
import { libraryAPI, usePersonalFiles, type NamedGrant } from "./personal_library";
import { useLibraryAccount, useNamedGrants } from "./use_named_grants";
import { PersonalFileDetails } from "./PersonalFileDetails";

type Item = Artifact | NamedGrant;
type Scope = "mine" | "shared";

function FileRows<T extends Item>({
  files,
  query,
  search,
  error,
  reload,
  more,
  pick,
  selected,
  shared,
  access,
  disabled,
}: {
  files?: T[];
  query: string;
  search: (value: string) => void;
  error: boolean;
  reload: () => void;
  more?: () => void;
  pick: (file: T) => void;
  selected?: string;
  shared?: boolean;
  access?: AbortSignal;
  disabled?: boolean;
}) {
  async function download(item: Item) {
    try {
      await libraryAPI.download(
        item,
        "pinned" in item ? item.version : item.current_version,
        access,
      );
    } catch {
      if (!access?.aborted)
        notify({
          message: "Couldn’t download this file. Check your access and try again.",
          tone: "error",
        });
      if (shared) reload();
    }
  }
  return (
    <>
      <SearchField
        aria-label="Search My Library"
        placeholder={shared ? "Search shared files" : "Search My Library"}
        value={query}
        onChange={(event) => search(event.target.value)}
      />
      {disabled ? (
        <EmptyState title="File sharing is unavailable on this server" />
      ) : error ? (
        <ErrorState title="Couldn’t load files" action={{ label: "Try again", onClick: reload }} />
      ) : !files ? (
        <PaneLoading label="Opening My Library" />
      ) : !files.length ? (
        <EmptyState
          icon={Library}
          title={
            query
              ? "No matching files"
              : shared
                ? "No files shared with you yet"
                : "No files in My Library yet"
          }
        />
      ) : (
        <div className="pt-2">
          {files.map((file) => (
            <ListRow
              key={file.id}
              label={file.name}
              leading={artifactKindIcons[artifactKind(file)]}
              selected={selected === file.id}
              description={
                "pinned" in file
                  ? "From " +
                    file.owner_name +
                    " · " +
                    (file.pinned ? "Version " : "Live version ") +
                    file.version +
                    " · " +
                    formatBytes(file.size)
                  : formatBytes(file.size) + " · Version " + file.current_version
              }
              onOpen={() => pick(file)}
              trailing={
                selected !== undefined ? (
                  <IconButton label={"Download " + file.name} onClick={() => void download(file)}>
                    <Download />
                  </IconButton>
                ) : undefined
              }
            />
          ))}
          {more && (
            <Button size="md" variant="quiet" onClick={more}>
              More files
            </Button>
          )}
        </div>
      )}
    </>
  );
}

export function PersonalFiles({ pick }: { pick: (file: Artifact) => void }) {
  const files = usePersonalFiles();
  return <FileRows {...files} pick={pick} />;
}

export function MyLibrary() {
  return useLibraryAccount() ? <AccountLibrary /> : null;
}

function AccountLibrary() {
  const [scope, setScope] = useState<Scope>("mine");
  const [id, select] = useState("");
  const [busy, setBusy] = useState(false);
  const [query, search] = useState("");
  const mine = usePersonalFiles();
  const shared = useNamedGrants("received");
  const received = shared.snapshot?.rows.filter((item) =>
    [item.name, item.owner_name].some((value) =>
      value.toLowerCase().includes(query.trim().toLowerCase()),
    ),
  );
  const own = scope === "mine";
  const item = (own ? mine.files : received)?.find((file) => file.id === id);
  const choose = (file: Item) => select(file.id);
  async function upload(previous?: Artifact) {
    if (busy) return;
    const generation = readAPISessionGeneration();
    setBusy(true);
    try {
      const extension = (name: string) => name.match(/\.[^.]+$/)?.[0].toLowerCase();
      const file = await pickFile({
        title: previous ? "Upload new version" : "Upload to My Library",
        accept: previous ? extension(previous.name) : undefined,
      });
      if (!file) return;
      if (previous && extension(previous.name) !== extension(file.name)) {
        notify({ message: "Choose a file with the same extension.", tone: "error" });
        return;
      }
      assertStableAPISession(generation);
      const saved = await libraryAPI.save(file, previous);
      assertStableAPISession(generation);
      mine.search("");
      mine.reload();
      select(saved.id);
    } catch {
      notify({
        message: previous
          ? "Couldn’t save this version. Check the latest version and try again."
          : "Couldn’t upload this file. Try again.",
        tone: "error",
      });
      mine.reload();
    } finally {
      setBusy(false);
    }
  }
  return (
    <FramedPage
      autoSaveId="my-library"
      toolbar={
        <FramedBar
          start={
            <Text size="page" weight="semibold">
              My Library
            </Text>
          }
        >
          {own && (
            <Button size="md" variant="primary" disabled={busy} onClick={() => void upload()}>
              <Upload />
              Upload
            </Button>
          )}
        </FramedBar>
      }
      end={
        item
          ? {
              id: "file-details",
              label: "Resize file details",
              width: 360,
              minWidth: 280,
              narrow: "cover",
              content: (
                <PersonalFileDetails
                  key={[
                    scope,
                    item.id,
                    "pinned" in item ? item.version : item.current_version,
                  ].join(":")}
                  item={item}
                  access={own ? undefined : shared.snapshot?.signal}
                  close={() => select("")}
                  busy={busy}
                  upload={(file) => void upload(file)}
                  sharingDisabled={shared.disabled}
                />
              ),
            }
          : undefined
      }
    >
      <div className="flex h-full min-h-0 flex-col gap-3 overflow-y-auto p-3">
        <ChoiceGroup
          label="Library view"
          value={scope}
          options={[
            { value: "mine", label: "My files" },
            { value: "shared", label: "Shared with me" },
          ]}
          disabled={busy}
          onChange={(value: Scope) => {
            select("");
            setScope(value);
          }}
          fill
        />
        <div>
          {own ? (
            <FileRows
              {...mine}
              selected={id}
              pick={choose}
              search={(value) => {
                select("");
                mine.search(value);
              }}
            />
          ) : (
            <FileRows
              files={received}
              query={query}
              search={(value) => {
                select("");
                search(value);
              }}
              error={shared.failed}
              disabled={shared.disabled}
              reload={shared.reload}
              pick={choose}
              selected={id}
              shared
              access={shared.snapshot?.signal}
            />
          )}
        </div>
      </div>
    </FramedPage>
  );
}
