# Adapter: CLI Coding Agents (Claude Code, OpenAI Codex, Gemini CLI)

Use this adapter when your host supports directory-based `SKILL.md` discovery.

## 1. Target Skill Directory Map

| Host Agent | Project-Scoped Path (Preferred for Noema Repo) | User-Global Path |
| :--- | :--- | :--- |
| **Claude Code** | `.claude/skills/noema-pedagogy` | `~/.claude/skills/noema-pedagogy` |
| **OpenAI Codex** | `.agents/skills/noema-pedagogy` | `~/.codex/skills/noema-pedagogy` |
| **Gemini CLI** | `.gemini/skills/noema-pedagogy` | `~/.gemini/skills/noema-pedagogy` |
| **Shared Multi-Agent Repo** | `.agents/skills/noema-pedagogy` + symlinks from `.claude/skills/` and `.gemini/skills/` | Same pattern under `~/` |

## 2. Mount Commands (Prefer Symlink for Zero Drift)

Assume source package lives at `<REPO>/skills/noema-pedagogy`:

```bash
# Example: Project-scoped mount for Claude Code, Codex, and Gemini CLI simultaneously
mkdir -p .claude/skills .agents/skills .gemini/skills
ln -sfn ../../skills/noema-pedagogy .claude/skills/noema-pedagogy
ln -sfn ../../skills/noema-pedagogy .agents/skills/noema-pedagogy
ln -sfn ../../skills/noema-pedagogy .gemini/skills/noema-pedagogy
```

- **Windows / No-Symlink Fallback**: Copy the entire folder (`SKILL.md`, `manifest.yaml`, `references/`, `examples/`) into the target directory and record `source_bundle_sha256` from `manifest.yaml` in a `.noema-sync.yaml` marker file.

## 3. Frontmatter Compatibility Rule
- Do **not** edit `<REPO>/skills/noema-pedagogy/SKILL.md` to add vendor-specific YAML keys.
- Verify `SKILL.md` parses cleanly with only `name`, `description`, `license`, and `metadata`.
