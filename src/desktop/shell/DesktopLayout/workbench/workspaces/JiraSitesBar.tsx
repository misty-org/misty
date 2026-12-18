import { useState } from "react";
import { Plus, Trash2 } from "lucide-react";
import { Badge, Button, IconButton, Input, OverflowFadeText, Text } from "@misty/ui";
import {
  addJiraSite,
  removeJiraSite,
  selectJiraSite,
  useJiraSites,
} from "./jira_helpers";

export function JiraSitesBar({
  scope,
  connectedSite,
}: {
  scope: string;
  connectedSite?: string | null;
}) {
  const sites = useJiraSites(scope);
  const [adding, setAdding] = useState(false);
  const [siteUrl, setSiteUrl] = useState("");
  const [label, setLabel] = useState("");
  const [error, setError] = useState("");

  const handleAdd = () => {
    setError("");
    try {
      addJiraSite(scope, siteUrl, label || undefined);
      setSiteUrl("");
      setLabel("");
      setAdding(false);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Enter a valid Jira site URL.");
    }
  };

  return (
    <div className="flex flex-col gap-1.5 border-b border-edge px-3 py-2">
      <div className="flex items-center justify-between gap-2">
        <Text size="meta" tone="muted">
          {sites.length > 0 ? `Jira sites (${sites.length})` : "Jira sites"}
        </Text>
        <Button
          type="button"
          size="sm"
          variant="quiet"
          icon={Plus}
          onClick={() => {
            setError("");
            setAdding((prev) => !prev);
          }}
        >
          Add Jira site
        </Button>
      </div>
      {adding && (
        <div className="flex flex-col gap-1.5">
          <Input
            aria-label="Jira site URL"
            value={siteUrl}
            onChange={(e) => setSiteUrl(e.target.value)}
            placeholder="https://team.atlassian.net"
          />
          <Input
            aria-label="Jira site label"
            value={label}
            onChange={(e) => setLabel(e.target.value)}
            placeholder="Label (optional)"
          />
          {error && (
            <Text size="meta" tone="danger">
              {error}
            </Text>
          )}
          <div className="flex justify-end gap-1.5">
            <Button type="button" size="sm" variant="secondary" onClick={() => setAdding(false)}>
              Cancel
            </Button>
            <Button type="button" size="sm" variant="primary" onClick={handleAdd}>
              Save site
            </Button>
          </div>
        </div>
      )}
      {sites.map((site) => {
        const isActive = Boolean(site.active || (connectedSite && connectedSite === site.siteUrl));
        return (
          <div key={site.id} className="flex items-center justify-between gap-2">
            <div className="flex min-w-0 items-center gap-1.5">
              <OverflowFadeText className="text-caption">{site.label}</OverflowFadeText>
              {isActive && <Badge tone="green">Active</Badge>}
            </div>
            <div className="flex items-center gap-1">
              {!site.active && (
                <Button
                  type="button"
                  size="sm"
                  variant="quiet"
                  onClick={() => selectJiraSite(scope, site.id)}
                >
                  Use
                </Button>
              )}
              <IconButton
                label={`Remove ${site.label}`}
                onClick={() => removeJiraSite(scope, site.id)}
              >
                <Trash2 />
              </IconButton>
            </div>
          </div>
        );
      })}
    </div>
  );
}
