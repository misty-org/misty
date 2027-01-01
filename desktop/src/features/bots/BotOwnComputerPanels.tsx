import { useCallback, useEffect, useState } from "react";
import {
  KeyRound,
  Play,
  Plus,
  RefreshCw,
  RotateCcw,
  ShieldAlert,
  Terminal,
  Trash2,
} from "lucide-react";
import {
  Badge,
  Button,
  ChoiceGroup,
  CodeBlock,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  Field,
  Input,
  Text,
  Textarea,
  notify,
} from "@misty-ui/desktop";
import {
  clearBotRefusedRequests,
  getBotEgressInfo,
  getBotSetupScripts,
  rollbackBotSetupScript,
  runBotSetupScript,
  saveBotBrokerSecrets,
  saveBotSetupScript,
  type BotBrokeredSecretRule,
  type BotEgressInfo,
  type BotSetupScriptStore,
} from "@api/native/botComputer";
import { errorText } from "@shared/lib/format";

type Tab = "setup" | "refused" | "secrets";

export function BotComputerManageDialog({
  open,
  botId,
  botName,
  allowedHosts,
  onClose,
}: {
  open: boolean;
  botId: string;
  botName: string;
  allowedHosts: readonly string[];
  onClose(): void;
}) {
  const [tab, setTab] = useState<Tab>("setup");
  const [setupStore, setSetupStore] = useState<BotSetupScriptStore | null>(null);
  const [repo, setRepo] = useState("default");
  const [script, setScript] = useState("");
  const [note, setNote] = useState("");
  const [savingSetup, setSavingSetup] = useState(false);
  const [runningSetup, setRunningSetup] = useState(false);

  const [egress, setEgress] = useState<BotEgressInfo | null>(null);
  const [rules, setRules] = useState<BotBrokeredSecretRule[]>([]);
  const [newSecretName, setNewSecretName] = useState("");
  const [newHeaderName, setNewHeaderName] = useState("Authorization");
  const [newDomains, setNewDomains] = useState("");
  const [savingRules, setSavingRules] = useState(false);

  const loadAll = useCallback(async () => {
    try {
      const [s, e] = await Promise.all([getBotSetupScripts(botId), getBotEgressInfo(botId)]);
      setSetupStore(s);
      const cur = s.versions.find((v) => v.version === s.current_version) ?? s.versions[0] ?? null;
      if (cur) {
        setRepo(cur.repo);
        setScript(cur.script);
      }
      setEgress(e);
      setRules(e.broker_secrets ?? []);
    } catch (cause) {
      notify({ tone: "error", message: errorText(cause) });
    }
  }, [botId]);

  useEffect(() => {
    if (open) void loadAll();
  }, [open, loadAll]);

  const handleSaveSetup = async () => {
    if (!script.trim()) return;
    setSavingSetup(true);
    try {
      const updated = await saveBotSetupScript(botId, {
        repo: repo.trim() || "default",
        script,
        note: note.trim(),
      });
      setSetupStore(updated);
      setNote("");
      notify({ message: `Saved setup script v${updated.current_version}.` });
    } catch (cause) {
      notify({ tone: "error", message: errorText(cause) });
    } finally {
      setSavingSetup(false);
    }
  };

  const handleRunSetup = async () => {
    setRunningSetup(true);
    try {
      const updated = await runBotSetupScript(botId);
      setSetupStore(updated);
      const cur = updated.versions.find((v) => v.version === updated.current_version);
      notify({
        tone: cur?.last_exit_code === 0 ? "neutral" : "error",
        message:
          cur?.last_exit_code === 0
            ? `Setup v${cur.version} succeeded in ${botName}'s computer.`
            : `Setup exited with code ${cur?.last_exit_code ?? "?"}. See build log below.`,
      });
    } catch (cause) {
      notify({ tone: "error", message: errorText(cause) });
    } finally {
      setRunningSetup(false);
    }
  };

  const handleRollback = async (version: number) => {
    try {
      const updated = await rollbackBotSetupScript(botId, version);
      setSetupStore(updated);
      const target = updated.versions.find((v) => v.version === version);
      if (target) {
        setRepo(target.repo);
        setScript(target.script);
      }
      notify({ message: `Switched active setup script back to v${version}.` });
    } catch (cause) {
      notify({ tone: "error", message: errorText(cause) });
    }
  };

  const handleClearRefused = async () => {
    try {
      await clearBotRefusedRequests(botId);
      setEgress((prev) => (prev ? { ...prev, refused: [] } : prev));
      notify({ message: "Cleared refused request history." });
    } catch (cause) {
      notify({ tone: "error", message: errorText(cause) });
    }
  };

  const persistBrokerRules = async (nextRules: BotBrokeredSecretRule[]) => {
    setSavingRules(true);
    try {
      const res = await saveBotBrokerSecrets(botId, nextRules);
      setRules(res.broker_secrets);
      notify({ message: "Saved secret broker rules." });
    } catch (cause) {
      notify({ tone: "error", message: errorText(cause) });
    } finally {
      setSavingRules(false);
    }
  };

  const addBrokerRule = () => {
    const secret_name = newSecretName.trim();
    const header_name = newHeaderName.trim() || "Authorization";
    const allowed_domains = newDomains
      .split(",")
      .map((d) => d.trim().toLowerCase())
      .filter(Boolean);
    if (!secret_name) return;
    if (allowed_domains.length === 0) {
      notify({
        tone: "error",
        message: "Enter at least one allowed domain for this brokered secret.",
      });
      return;
    }
    const next = [
      ...rules.filter((r) => r.secret_name !== secret_name),
      { secret_name, header_name, allowed_domains },
    ];
    setNewSecretName("");
    setNewHeaderName("Authorization");
    setNewDomains("");
    void persistBrokerRules(next);
  };

  const currentSetup =
    setupStore?.versions.find((v) => v.version === setupStore.current_version) ??
    setupStore?.versions[0] ??
    null;

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent size="lg" layout="scroll">
        <DialogHeader>
          <DialogTitle>{botName}’s computer</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          <div className="flex items-center justify-between gap-2">
            <ChoiceGroup<Tab>
              label="Computer settings section"
              value={tab}
              onChange={setTab}
              options={[
                { value: "setup", label: "Setup & versions" },
                {
                  value: "refused",
                  label: `Refused requests (${egress?.refused.length ?? 0})`,
                },
                { value: "secrets", label: `Secret broker (${rules.length})` },
              ]}
            />
            <Button variant="quiet" size="sm" icon={RefreshCw} onClick={() => void loadAll()}>
              Refresh
            </Button>
          </div>

          {tab === "setup" ? (
            <div className="flex flex-col gap-3">
              <Text size="caption" tone="muted" wrap>
                Define a setup script for a repository, build/run it inside {botName}’s Linux
                computer with logs, and roll back to any earlier version.
              </Text>
              <div className="grid grid-cols-2 gap-2">
                <Field label="Repository or scope">
                  <Input
                    value={repo}
                    onChange={(e) => setRepo(e.target.value)}
                    placeholder="default or owner/repo"
                  />
                </Field>
                <Field label="Version note">
                  <Input
                    value={note}
                    onChange={(e) => setNote(e.target.value)}
                    placeholder="e.g. Install Node 22 and ripgrep"
                  />
                </Field>
              </div>
              <Field label="Setup script (sh)">
                <Textarea
                  variant="code"
                  rows={6}
                  value={script}
                  onChange={(e) => setScript(e.target.value)}
                  placeholder={"#!/bin/sh\nset -e\n# Install toolchains or project deps here"}
                />
              </Field>
              <div className="flex items-center justify-end gap-2">
                <Button
                  variant="secondary"
                  size="sm"
                  disabled={savingSetup || !script.trim()}
                  onClick={() => void handleSaveSetup()}
                >
                  Save new version
                </Button>
                <Button
                  variant="primary"
                  size="sm"
                  icon={Play}
                  disabled={runningSetup || !currentSetup}
                  onClick={() => void handleRunSetup()}
                >
                  Run current setup
                </Button>
              </div>

              {currentSetup?.last_build_log ? (
                <div className="flex flex-col gap-1.5">
                  <div className="flex items-center gap-2">
                    <Text bare tone="muted">
                      <Terminal aria-hidden="true" />
                    </Text>
                    <Text size="caption" weight="medium">
                      Build log (v{currentSetup.version})
                    </Text>
                    <Badge tone={currentSetup.last_exit_code === 0 ? "green" : "red"}>
                      exit {currentSetup.last_exit_code ?? "?"}
                    </Badge>
                  </div>
                  <div className="max-h-44 overflow-auto rounded-[var(--radius-sm)]">
                    <CodeBlock code={currentSetup.last_build_log} />
                  </div>
                </div>
              ) : null}

              {setupStore && setupStore.versions.length > 0 ? (
                <div className="flex flex-col gap-1.5 border-t border-[var(--workbench-divider)] pt-3">
                  <Text size="caption" weight="medium">
                    Saved versions ({setupStore.versions.length})
                  </Text>
                  <div className="flex max-h-40 flex-col gap-1 overflow-y-auto">
                    {setupStore.versions.map((ver) => {
                      const active = ver.version === setupStore.current_version;
                      return (
                        <div
                          key={ver.version}
                          className="flex items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--workbench-divider)] px-2.5 py-1.5"
                        >
                          <div className="min-w-0">
                            <div className="flex items-center gap-1.5">
                              <Text size="caption" weight="medium">
                                {[`v${ver.version}`, ver.note].filter(Boolean).join(", ")}
                              </Text>
                              <Badge>{ver.repo}</Badge>
                              {active ? <Badge tone="green">Active</Badge> : null}
                            </div>
                            <Text size="micro" tone="muted">
                              {new Date(ver.created_at_ms).toLocaleString()}
                              {ver.last_exit_code !== null && ver.last_exit_code !== undefined
                                ? `, last build exit ${ver.last_exit_code}`
                                : ""}
                            </Text>
                          </div>
                          {!active ? (
                            <Button
                              variant="secondary"
                              size="sm"
                              icon={RotateCcw}
                              onClick={() => void handleRollback(ver.version)}
                            >
                              Roll back
                            </Button>
                          ) : null}
                        </div>
                      );
                    })}
                  </div>
                </div>
              ) : null}
            </div>
          ) : null}

          {tab === "refused" ? (
            <div className="flex flex-col gap-3">
              <div className="flex items-center justify-between gap-2">
                <Text size="caption" tone="muted" wrap>
                  Allowed hosts on this Bot’s card:{" "}
                  {allowedHosts.length > 0 ? allowedHosts.join(", ") : "none (offline by default)"}
                </Text>
                {(egress?.refused.length ?? 0) > 0 ? (
                  <Button
                    variant="quiet"
                    size="sm"
                    icon={Trash2}
                    onClick={() => void handleClearRefused()}
                  >
                    Clear log
                  </Button>
                ) : null}
              </div>

              {!egress || egress.refused.length === 0 ? (
                <EmptyState
                  icon={ShieldAlert}
                  title="No refused requests yet"
                  line="Whenever a command inside this Bot's computer tries to reach an unapproved host or blocked category, the blocked request is logged here with the exact rule."
                />
              ) : (
                <div className="flex max-h-72 flex-col gap-1.5 overflow-y-auto">
                  {egress.refused.map((ev, i) => (
                    <div
                      key={`${ev.at_ms}-${ev.host}-${i}`}
                      className="flex flex-col gap-1 rounded-[var(--radius-sm)] border border-[var(--workbench-divider)] px-3 py-2"
                    >
                      <div className="flex items-center justify-between gap-2">
                        <div className="flex items-center gap-2">
                          <Text size="caption">
                            {ev.host}:{ev.port}
                          </Text>
                          <Badge tone="red">
                            {ev.rule === "blocked_category"
                              ? "Blocked category"
                              : ev.rule === "secret_domain_not_allowed"
                                ? "Secret domain blocked"
                                : "Host not allowed"}
                          </Badge>
                        </div>
                        <Text size="micro" tone="muted">
                          {new Date(ev.at_ms).toLocaleString()}
                        </Text>
                      </div>
                      <Text size="caption" tone="muted" wrap>
                        {ev.reason}
                      </Text>
                    </div>
                  ))}
                </div>
              )}
            </div>
          ) : null}

          {tab === "secrets" ? (
            <div className="flex flex-col gap-3">
              <Text size="caption" tone="muted" wrap>
                Bind secrets from your local Secrets vault to host-side HTTP header injection for
                this Bot’s requests. Raw values never enter the VM, never sync, and are only sent to
                the allowed domains listed below (blocked attempts appear under Refused requests).
              </Text>
              <div className="grid grid-cols-3 gap-2">
                <Field label="Vault secret name">
                  <Input
                    value={newSecretName}
                    onChange={(e) => setNewSecretName(e.target.value)}
                    placeholder="GITHUB_TOKEN"
                  />
                </Field>
                <Field label="HTTP header">
                  <Input
                    value={newHeaderName}
                    onChange={(e) => setNewHeaderName(e.target.value)}
                    placeholder="Authorization"
                  />
                </Field>
                <Field label="Allowed domains (required, comma)">
                  <Input
                    value={newDomains}
                    onChange={(e) => setNewDomains(e.target.value)}
                    placeholder="api.github.com"
                  />
                </Field>
              </div>
              <div className="flex justify-end">
                <Button
                  variant="secondary"
                  size="sm"
                  icon={Plus}
                  disabled={savingRules || !newSecretName.trim() || !newDomains.trim()}
                  onClick={addBrokerRule}
                >
                  Add broker rule
                </Button>
              </div>

              {rules.length === 0 ? (
                <EmptyState
                  icon={KeyRound}
                  title="No brokered secrets"
                  line="Add a rule above to let this Bot make host-brokered HTTP calls using a vault secret restricted to approved domains."
                />
              ) : (
                <div className="flex flex-col gap-1.5">
                  {rules.map((rule) => (
                    <div
                      key={rule.secret_name}
                      className="flex items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--workbench-divider)] px-3 py-2"
                    >
                      <div className="min-w-0">
                        <Text size="caption" weight="medium">
                          {rule.secret_name} → {rule.header_name}
                        </Text>
                        <Text size="micro" tone="muted">
                          Allowed domains: {rule.allowed_domains.join(", ")}
                        </Text>
                      </div>
                      <Button
                        variant="quiet"
                        size="sm"
                        icon={Trash2}
                        disabled={savingRules}
                        onClick={() =>
                          void persistBrokerRules(
                            rules.filter((r) => r.secret_name !== rule.secret_name),
                          )
                        }
                      >
                        Remove
                      </Button>
                    </div>
                  ))}
                </div>
              )}
            </div>
          ) : null}
        </DialogBody>
        <DialogFooter>
          <Button variant="primary" onClick={onClose}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
