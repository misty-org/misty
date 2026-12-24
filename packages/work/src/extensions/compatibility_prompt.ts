/** Asks an AI to write the manifest a repository is missing. */
export function buildCompatibilityPrompt(repoUrl: string): string {
  return `Convert the repository ${repoUrl} into a valid Misty Extension manifest named misty-extensions.json matching this schema:

{
  "schemaVersion": 1,
  "id": "owner/repo",
  "name": "Human-readable name",
  "repoUrl": "${repoUrl}",
  "description": "Short summary",
  "extensions": [
    {
      "id": "unique-id",
      "kind": "mcp",
      "name": "Server name",
      "description": "What it does",
      "version": "1.0.0",
      "transport": {
        "type": "http",
        "url": "https://example.com/mcp"
      }
    },
    {
      "id": "unique-skill-id",
      "kind": "skill",
      "name": "Skill name",
      "description": "What it does",
      "version": "1.0.0",
      "path": "skills/my-skill/SKILL.md"
    }
  ]
}

Rules:
- Use "type": "http" | "sse" with "url" for remote MCP servers, or "type": "stdio" with "command", optional "args", and optional "env" for local CLI MCP servers.
- Include every SKILL.md file in the repo as a "kind": "skill" entry with its repo-relative "path".
- Output only valid JSON with no markdown fences or extra text.`;
}
