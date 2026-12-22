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
