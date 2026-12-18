export type RemoteMcpDirectoryEntry = {
  id: string;
  name: string;
  publisher: string;
  description: string;
  url: string;
  category: "Issues" | "Docs" | "Design" | "Code" | "Observability" | "Cloud" | "Data" | "Payments";
};

/**
 * Verified first-party HTTPS Remote MCP servers supporting keyless OAuth 2.1
 * Dynamic Client Registration (DCR) through Misty's Rust host (`direct_apps_connect`).
 */
export const OFFICIAL_REMOTE_MCP_DIRECTORY: readonly RemoteMcpDirectoryEntry[] = [
  {
    id: "linear",
    name: "Linear",
    publisher: "Linear",
    description: "Issues, projects, cycles, and team roadmaps over official Remote MCP.",
    url: "https://mcp.linear.app/mcp",
    category: "Issues",
  },
  {
    id: "notion",
    name: "Notion",
    publisher: "Notion",
    description: "Search and edit workspace pages, docs, and databases over Remote MCP.",
    url: "https://mcp.notion.com/mcp",
    category: "Docs",
  },
  {
    id: "figma",
    name: "Figma",
    publisher: "Figma",
    description: "Inspect Figma frames, variables, and design tokens over Remote MCP.",
    url: "https://mcp.figma.com/mcp",
    category: "Design",
  },
  {
    id: "atlassian",
    name: "Atlassian (Jira & Confluence)",
    publisher: "Atlassian",
    description: "Jira issues and Confluence pages via Atlassian's official Remote MCP.",
    url: "https://mcp.atlassian.com/v1/mcp",
    category: "Issues",
  },
  {
    id: "github",
    name: "GitHub",
    publisher: "GitHub",
    description: "Repositories, pull requests, issues, and Actions via GitHub Remote MCP.",
    url: "https://api.githubcopilot.com/mcp/",
    category: "Code",
  },
  {
    id: "sentry",
    name: "Sentry",
    publisher: "Sentry",
    description: "Error traces, releases, and issue triage via Sentry Remote MCP.",
    url: "https://mcp.sentry.dev/mcp",
    category: "Observability",
  },
  {
    id: "cloudflare",
    name: "Cloudflare",
    publisher: "Cloudflare",
    description: "Workers, KV, D1, R2, and observability over Cloudflare Remote MCP.",
    url: "https://bindings.mcp.cloudflare.com/mcp",
    category: "Cloud",
  },
  {
    id: "vercel",
    name: "Vercel",
    publisher: "Vercel",
    description: "Deployments, build logs, and projects via Vercel Remote MCP.",
    url: "https://mcp.vercel.com",
    category: "Cloud",
  },
  {
    id: "supabase",
    name: "Supabase",
    publisher: "Supabase",
    description: "Postgres schemas, branches, and edge functions over Supabase Remote MCP.",
    url: "https://mcp.supabase.com/mcp",
    category: "Data",
  },
  {
    id: "stripe",
    name: "Stripe",
    publisher: "Stripe",
    description: "Customers, invoices, and subscriptions via Stripe Remote MCP.",
    url: "https://mcp.stripe.com",
    category: "Payments",
  },
  {
    id: "canva",
    name: "Canva",
    publisher: "Canva",
    description: "Designs, brand kits, and exports over Canva Remote MCP.",
    url: "https://mcp.canva.com/mcp",
    category: "Design",
  },
  {
    id: "posthog",
    name: "PostHog",
    publisher: "PostHog",
    description: "Product analytics, feature flags, and experiments via PostHog Remote MCP.",
    url: "https://mcp.posthog.com/mcp",
    category: "Observability",
  },
];

export type ExternalOAuthProvider = {
  id: string;
  name: string;
  envPrefix: string;
  scopes: readonly string[];
};

/**
 * Config-driven OAuth 2.0 providers supported by the local broker.
 * Client credentials are supplied locally via config or `MISTY_OAUTH_<PROVIDER>_*`.
 */
export const EXTERNAL_OAUTH_PROVIDERS: readonly ExternalOAuthProvider[] = [
  { id: "github", name: "GitHub", envPrefix: "MISTY_OAUTH_GITHUB", scopes: ["repo", "read:user"] },
  { id: "gitlab", name: "GitLab", envPrefix: "MISTY_OAUTH_GITLAB", scopes: ["api", "read_user"] },
  {
    id: "bitbucket",
    name: "Bitbucket",
    envPrefix: "MISTY_OAUTH_BITBUCKET",
    scopes: ["repository", "pullrequest"],
  },
  {
    id: "azure_devops",
    name: "Azure DevOps",
    envPrefix: "MISTY_OAUTH_AZURE_DEVOPS",
    scopes: ["vso.code_write", "vso.work"],
  },
  {
    id: "gitea",
    name: "Gitea",
    envPrefix: "MISTY_OAUTH_GITEA",
    scopes: ["read:user", "write:repository"],
  },
  { id: "linear", name: "Linear", envPrefix: "MISTY_OAUTH_LINEAR", scopes: ["read", "write"] },
  {
    id: "jira",
    name: "Jira",
    envPrefix: "MISTY_OAUTH_JIRA",
    scopes: ["read:jira-work", "write:jira-work", "offline_access"],
  },
  {
    id: "slack",
    name: "Slack",
    envPrefix: "MISTY_OAUTH_SLACK",
    scopes: ["channels:read", "chat:write"],
  },
  {
    id: "discord",
    name: "Discord",
    envPrefix: "MISTY_OAUTH_DISCORD",
    scopes: ["identify", "guilds"],
  },
  { id: "telegram", name: "Telegram", envPrefix: "MISTY_OAUTH_TELEGRAM", scopes: [] },
  { id: "lark", name: "Lark", envPrefix: "MISTY_OAUTH_LARK", scopes: ["im:message"] },
  {
    id: "google",
    name: "Google Workspace",
    envPrefix: "MISTY_OAUTH_GOOGLE",
    scopes: ["openid", "email", "profile"],
  },
];
