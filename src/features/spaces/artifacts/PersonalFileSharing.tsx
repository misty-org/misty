import { useEffect, useState } from "react";
import { Copy } from "lucide-react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Input,
  ArtifactLinkLifetime,
  ArtifactPublishedLink,
  formatArtifactExpiry,
  OptionSelect,
  PaneLoading,
  Text,
  notify,
  useConfirmDelete,
} from "@misty/ui";
import { APIRequestError, readAPISessionGeneration, assertStableAPISession } from "@/api/client";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { formatBytes } from "@/shared/lib/format";
import type { Artifact } from "./artifact_types";
import {
  libraryAPI,
  type CopyRequest,
  type CopyReview,
  type Destination,
  type NamedGrant,
} from "./personal_library";
import { assertGrant, copyArtifactLink, grantCurrent } from "./artifact_links";
import { useNamedGrants } from "./use_named_grants";

type Props = { item: Artifact; version: number };

export function FileSharing({ item, version }: Props) {
  const { snapshot, failed, reload } = useNamedGrants(item);
  const { confirm, dialog } = useConfirmDelete();
  const [username, setUsername] = useState("");
  const [busy, setBusy] = useState(false);
  const [duration, setDuration] = useState(604800);
  const [mode, setMode] = useState("pinned");
  const [generation] = useState(readAPISessionGeneration);
  const recipient = username.trim().replace(/^@/, "");
  const live = mode === "live" && version === item.current_version;
  async function share() {
    if (!recipient || busy || !snapshot || snapshot.signal.aborted) return;
    setBusy(true);
    try {
      assertStableAPISession(generation);
      const result = await libraryAPI.grant(item.id, recipient, live ? 0 : version, duration);
      assertStableAPISession(generation);
      if (
        !grantCurrent(result, true) ||
        result.pinned !== !live ||
        (!live && result.version !== version) ||
        (duration > 0 && !result.expires_at)
      )
        throw Error();
      setUsername("");
      notify({
        message:
          "Shared with @" +
          result.recipient_name +
          ". " +
          formatArtifactExpiry(result.expires_at) +
          ".",
      });
    } catch (error) {
      if (generation !== readAPISessionGeneration()) return;
      notify({
        message:
          error instanceof APIRequestError && error.status === 409
            ? "Check existing access for this person and edit the link expiration there."
            : duration
              ? "Couldn’t confirm the timed link. Check the username, existing access and server support."
              : "Couldn’t confirm this share. Check the username and your access.",
        tone: "error",
      });
    } finally {
      setBusy(false);
      if (generation === readAPISessionGeneration()) reload();
    }
  }
  async function changeExpiry(grant: NamedGrant, signal: AbortSignal, seconds: number) {
    assertGrant(grant, generation, signal, true);
    const updated = await libraryAPI.grantExpiry(grant.id, seconds);
    assertStableAPISession(generation);
    if (
      !grantCurrent(updated, true) ||
      updated.id !== grant.id ||
      updated.recipient_id !== grant.recipient_id ||
      updated.pinned !== grant.pinned ||
      (grant.pinned && updated.version !== grant.version) ||
      !!seconds !== !!updated.expires_at
    ) {
      throw Error("Refresh this link.");
    }
    reload();
    notify({
      message:
        "Updated access for @" +
        updated.recipient_name +
        ". " +
        formatArtifactExpiry(updated.expires_at) +
        ".",
    });
  }
  function revoke(grant: NamedGrant, signal: AbortSignal) {
    void confirm({
      title: "Revoke access for @" + grant.recipient_name + "?",
      what:
        (grant.pinned ? "Access to version " + grant.version : "Live access") +
        " will end. Other shares and downloaded copies will remain.",
      confirmLabel: "Revoke",
      onConfirm: async () => {
        assertGrant(grant, generation, signal, true);
        await libraryAPI.revoke(grant.id);
        assertStableAPISession(generation);
        reload();
      },
    });
  }
  return (
    <div className="flex flex-col gap-3">
      {dialog}
      <Text weight="semibold">Share read-only access</Text>
      <Input
        aria-label="Recipient username"
        placeholder="@username"
        value={username}
        disabled={busy}
        onChange={(event) => setUsername(event.target.value)}
      />
      <OptionSelect
        aria-label="Shared version"
        value={live ? "live" : "pinned"}
        onValueChange={setMode}
        disabled={busy || version !== item.current_version}
        options={[
          { label: "Version " + version + " only", value: "pinned" },
          { label: "Current and future versions", value: "live" },
        ]}
      />
      <ArtifactLinkLifetime value={duration} disabled={busy} onChange={setDuration} />
      <Text size="meta" tone="muted" wrap>
        {recipient ? (
          <>
            @{recipient} can view and download{" "}
            {live ? "this and future versions" : "version " + version} of {item.name}.{" "}
          </>
        ) : null}
        Only the named recipient can open the link in Misty.
      </Text>
      <div>
        <Button
          size="md"
          variant="secondary"
          disabled={!recipient || busy || !snapshot}
          onClick={() => void share()}
        >
          Share
        </Button>
      </div>
      {failed ? (
        <Button size="sm" variant="quiet" onClick={reload}>
          Retry access list
        </Button>
      ) : !snapshot ? (
        <PaneLoading inline label="Checking access" />
      ) : snapshot.rows.length === 0 ? (
        <Text size="meta" tone="muted">
          Only you have access
        </Text>
      ) : (
        <div>
          <Text size="meta" weight="semibold" tone="muted">
            People with access
          </Text>
          {snapshot.rows.map((grant) => (
            <ArtifactPublishedLink
              key={grant.id}
              label={"@" + grant.recipient_name}
              access={grant.pinned ? "Version " + grant.version : "Current and future versions"}
              disabled={busy}
              onCopy={() => copyArtifactLink(grant, generation, snapshot.signal, true)}
              expiresAt={grant.expires_at}
              onChangeExpiry={(seconds) => changeExpiry(grant, snapshot.signal, seconds)}
              onRevoke={() => revoke(grant, snapshot.signal)}
            />
          ))}
        </div>
      )}
    </div>
  );
}

export function CopyToSpace(props: Props) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <Button size="sm" variant="secondary" onClick={() => setOpen(true)}>
        <Copy />
        Copy to Space
      </Button>
      {open && <CopyDialog {...props} close={() => setOpen(false)} />}
    </>
  );
}

function CopyDialog({ item, version, close }: Props & { close: () => void }) {
  const [generation] = useState(readAPISessionGeneration);
  const spaces = useSpacesStore((state) => state.spaces);
  const [options, setOptions] = useState<Destination[]>();
  const [id, select] = useState("");
  const [attempt, setAttempt] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [ready, setReady] = useState<{ request: CopyRequest; review: CopyReview }>();
  const choices = options?.filter((option) =>
    spaces.some((space) => space.id === option.id && !space.is_personal),
  );
  const destination = choices?.find((option) => option.id === id)?.id;
  useEffect(() => {
    const c = new AbortController();
    void libraryAPI
      .destinations(c.signal)
      .then((rows) => {
        if (!c.signal.aborted) setOptions(rows);
      })
      .catch(() => {
        if (!c.signal.aborted) setError("Couldn’t load Spaces. Check your connection.");
      });
    return () => c.abort();
  }, [attempt]);
  useEffect(() => {
    setReady(undefined);
    if (!destination) return;
    const c = new AbortController();
    const request: CopyRequest = {
      source: { kind: "personal", id: item.id, version },
      destination,
      nonce: crypto.randomUUID(),
    };
    void libraryAPI
      .review(request, c.signal)
      .then((review) => {
        if (c.signal.aborted) return;
        if (
          review.destination.id !== destination ||
          review.version !== version ||
          !review.confirmation
        )
          throw new Error();
        setReady({ request, review });
      })
      .catch(() => {
        if (!c.signal.aborted)
          setError("Can’t copy this version here. Check your access or choose another Space.");
      });
    return () => c.abort();
  }, [item.id, version, destination, attempt]);
  const selected = ready && ready.request.destination === destination ? ready : undefined;
  async function copy() {
    if (busy || !selected) return;
    setBusy(true);
    setError("");
    try {
      assertStableAPISession(generation);
      await libraryAPI.copy(selected.request, selected.review);
      assertStableAPISession(generation);
      notify({ message: "Copied to " + selected.review.destination.name });
      close();
    } catch {
      setError("Couldn’t confirm the copy. Check your connection, storage and access.");
      setBusy(false);
    }
  }
  return (
    <Dialog
      open
      onOpenChange={(next) => {
        if (!next && !busy) close();
      }}
    >
      <DialogContent size="sm" layout="scroll">
        <DialogHeader>
          <DialogTitle>Copy to Space</DialogTitle>
          <DialogDescription>
            The Space keeps its own copy even if you revoke access to the original.
          </DialogDescription>
        </DialogHeader>
        <DialogBody>
          <div className="flex flex-col gap-3">
            <Text weight="medium" wrap>
              {item.name} (version {version})
            </Text>
            {choices?.length ? (
              <OptionSelect
                aria-label="Destination Space"
                placeholder="Choose a Space"
                disabled={busy}
                value={destination ?? ""}
                options={choices.map((d) => ({ label: d.name, value: d.id }))}
                onValueChange={(value) => {
                  if (value === id) return;
                  setError("");
                  setReady(undefined);
                  select(value);
                }}
              />
            ) : choices ? (
              <Text wrap>You don’t have a shared Space where you can save files.</Text>
            ) : null}
            {selected && (
              <Text wrap>
                {selected.review.destination.audience} can read this copy (
                {formatBytes(selected.review.size)}).
              </Text>
            )}
            {error ? (
              <>
                <Text wrap>{error}</Text>
                {!selected && (
                  <Button
                    size="sm"
                    variant="quiet"
                    onClick={() => {
                      setError("");
                      setAttempt((n) => n + 1);
                    }}
                  >
                    Try again
                  </Button>
                )}
              </>
            ) : (
              (!choices || (destination && !selected)) && (
                <PaneLoading inline label="Checking destination" />
              )
            )}
          </div>
        </DialogBody>
        <DialogFooter>
          <Button size="md" variant="quiet" disabled={busy} onClick={close}>
            Cancel
          </Button>
          <Button
            size="md"
            variant="primary"
            disabled={busy || !selected}
            onClick={() => void copy()}
          >
            Copy version
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
