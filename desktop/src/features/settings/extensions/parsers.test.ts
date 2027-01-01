import { describe, expect, it } from "vitest";
import { buildCompatibilityPrompt } from "@misty/agent-kit/extensions/compatibilityPrompt";
import { parseGitHubExtensionSource } from "./parsers";

describe("parseGitHubExtensionSource", () => {
  it("parses native misty-extensions.json manifest", () => {
    const result = parseGitHubExtensionSource({
      repoUrl: "https://github.com/misty-org/extensions",
      filePath: "misty-extensions.json",
      content: JSON.stringify({
        schemaVersion: 1,
        name: "Misty Official",
        extensions: [
          {
            id: "linear",
            kind: "mcp",
            name: "Linear",
            description: "Issues and cycles",
            version: "1.4.2",
            transport: { type: "http", url: "https://mcp.linear.app/mcp" },
          },
          {
            id: "deploy",
            kind: "skill",
            name: "Deploy",
            description: "Release checklist",
            version: "1.0.0",
            path: "skills/deploy/SKILL.md",
          },
        ],
      }),
    });

    expect(result.detectedFormat).toBe("misty-manifest");
    expect(result.extensions).toHaveLength(2);
    expect(result.extensions[0]).toMatchObject({ kind: "mcp", name: "Linear" });
    expect(result.extensions[1]).toMatchObject({
      kind: "skill",
      path: "skills/deploy/SKILL.md",
    });
  });

  it("parses Claude Code marketplace.json", () => {
    const result = parseGitHubExtensionSource({
      repoUrl: "https://github.com/anthropics/skills",
      filePath: ".claude-plugin/marketplace.json",
      content: JSON.stringify({
        name: "anthropic-agent-skills",
        plugins: [
          {
            name: "frontend-design",
            description: "UI craft",
            version: "1.2.0",
            source: "./",
            skills: ["./skills/frontend-design"],
          },
        ],
      }),
    });

    expect(result.detectedFormat).toBe("claude-marketplace");
    expect(result.extensions).toHaveLength(1);
    expect(result.extensions[0]).toMatchObject({
      kind: "skill",
      name: "frontend-design",
      path: "./skills/frontend-design",
      version: "1.2.0",
    });
  });

  it("parses standard .mcp.json with http and stdio servers", () => {
    const result = parseGitHubExtensionSource({
      repoUrl: "https://github.com/example/mcp-pack",
      filePath: ".mcp.json",
      content: JSON.stringify({
        mcpServers: {
          notion: { type: "http", url: "https://mcp.notion.com/mcp" },
          postgres: { command: "npx", args: ["-y", "@modelcontextprotocol/server-postgres"] },
        },
      }),
    });

    expect(result.detectedFormat).toBe("mcp-json");
    expect(result.extensions).toHaveLength(2);
    expect(result.extensions[0]).toMatchObject({
      kind: "mcp",
      name: "notion",
      transport: { type: "http", url: "https://mcp.notion.com/mcp" },
    });
    expect(result.extensions[1]).toMatchObject({
      kind: "mcp",
      name: "postgres",
      transport: { type: "stdio", command: "npx" },
    });
  });

  it("parses official MCP Registry server.json", () => {
    const result = parseGitHubExtensionSource({
      repoUrl: "https://github.com/linear/mcp-server",
      filePath: "server.json",
      content: JSON.stringify({
        name: "io.linear/mcp",
        description: "Linear MCP server",
        version: "2.0.0",
        remotes: [{ type: "streamable-http", url: "https://mcp.linear.app/mcp" }],
      }),
    });

    expect(result.detectedFormat).toBe("mcp-registry-server");
    expect(result.extensions[0]).toMatchObject({
      kind: "mcp",
      name: "io.linear/mcp",
      transport: { type: "http", url: "https://mcp.linear.app/mcp" },
    });
  });

  it("parses standalone SKILL.md with frontmatter", () => {
    const result = parseGitHubExtensionSource({
      repoUrl: "https://github.com/owner/my-skills",
      filePath: "skills/pr-reviewer/SKILL.md",
      content: `---\nname: "pr-reviewer"\ndescription: 'Structured code review'\n---\n# Instructions\n`,
    });

    expect(result.detectedFormat).toBe("skill-markdown");
    expect(result.extensions[0]).toMatchObject({
      kind: "skill",
      name: "pr-reviewer",
      description: "Structured code review",
      path: "skills/pr-reviewer/SKILL.md",
    });
  });

  it("falls back to unknown for unsupported JSON and provides AI adapter prompt", () => {
    const result = parseGitHubExtensionSource({
      repoUrl: "https://github.com/weird/repo",
      filePath: "custom.json",
      content: JSON.stringify({ hello: "world" }),
    });
    expect(result.detectedFormat).toBe("unknown");
    expect(result.extensions).toHaveLength(0);

    const prompt = buildCompatibilityPrompt("https://github.com/weird/repo");
    expect(prompt).toContain("misty-extensions.json");
    expect(prompt).toContain("https://github.com/weird/repo");
  });
});
