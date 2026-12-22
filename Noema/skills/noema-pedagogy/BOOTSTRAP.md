# Universal Agent Self-Transpilation Protocol (`BOOTSTRAP.md`)

**Purpose**: Enable **any** AI agent (Claude Code, OpenAI Codex, Gemini CLI/App, Cursor,
Windsurf, Copilot, or a shell-less web chat assistant) to inspect its own environment and
convert `noema-pedagogy` into its native Skill / Rule / Instruction format without manual porting.

> **User trigger**: *"Read `noema-pedagogy/BOOTSTRAP.md` and convert/install this skill for yourself."*

---

## Step 1 — Environment & Capability Probe

Inspect your host environment and record these four facts before writing any files:

1. **Host Agent Identity & Native Skill Target**:
   - **Claude Code** → Project: `.claude/skills/noema-pedagogy/` | User: `~/.claude/skills/noema-pedagogy/`
   - **OpenAI Codex** → Project: `.agents/skills/noema-pedagogy/` | User: `~/.codex/skills/noema-pedagogy/`
   - **Gemini CLI / Antigravity** → Project: `.gemini/skills/noema-pedagogy/` | User: `~/.gemini/skills/noema-pedagogy/`
   - **Cursor** → `.cursor/rules/noema-pedagogy.mdc` (or `.cursor/skills/noema-pedagogy/` if supported)
   - **Windsurf / GitHub Copilot / Generic Repo Agent** → `.windsurf/rules/`, `.github/copilot-instructions.md`, or `AGENTS.md`
   - **Shell-less Chat / Custom GPT / Gem / Project Instructions** → Single inlined Markdown prompt
2. **Filesystem & Symlink Capability**: Can you create directory symlinks (`ln -s`) or copy folders?
3. **Runtime**. Try the local Noema MCP guide first. When compile, check, evidence and frame are available, use Full-Loop. Otherwise probe the host CLI with `noema --help`. Use Draft-Only if neither runtime is available.
4. **Source Integrity**: Read `manifest.yaml` and note `version`, `dsl_version`, and `bundle_sha256`.

---

## Step 2 — Choose Adapter & Transpile

Read the matching adapter file and execute it cleanly:

- **Directory-based Skills (Claude Code, Codex, Gemini CLI)** → follow `adapters/cli-symlink.md`.
  - **Preferred**: Symlink the entire `noema-pedagogy/` directory to preserve a single source of truth.
  - **Fallback** (if symlinks unsupported on Windows/sandbox): Copy the full directory (`SKILL.md`, `manifest.yaml`, `references/`, `examples/`).
  - Keep `SKILL.md` YAML frontmatter strictly within standard keys (`name`, `description`, `license`, `metadata`) unless your host mandates a host-specific header — if so, generate a thin wrapper without mutating the source repo.
- **Single-File Rules / IDE / Shell-less Chat** → follow `adapters/ide-and-chat.md`.
  - Flatten `SKILL.md` + essential excerpts from `references/` into the host's native format.
  - Omit CLI steps in draft-only runtimes. Retain the DSL boundaries, version, and static verification requirements.
  - Stamp the generated file header with:
    ```yaml
    # transpiled_from: noema-pedagogy <version from manifest.yaml>
    # dsl_version: "0.2"
    # source_bundle_sha256: <from manifest.yaml>
    # runtime_tier: Full-Loop | Draft-Only
    ```
    This allows future drift detection: if `manifest.yaml`'s `bundle_sha256` changes, re-run `BOOTSTRAP.md`.

---

## Step 3 — Mandatory Installation Smoke Test

Do **not** report installation complete until you pass this 3-part smoke test using your newly installed native skill:

1. **Discovery Check**: Confirm your host can locate and load `noema-pedagogy` (e.g., verify file path exists and YAML frontmatter parses cleanly).
2. **Micro-Planning Dry Run**: On the prompt *"Explain why the determinant of a 2×2 matrix is an area scaling factor (undergrad, quick check)"*, verify you can produce:
   - `target_misconception` (e.g., "determinant is just an arbitrary `ad - bc` formula"),
   - `core_invariant` (unit square area under linear map),
   - A valid template + macro choice from `references/template-macro-map.md`,
   - A `world {}` block with `dsl_version = "0.2"` and ≥ 1 `assert`.
3. **Report Status Concisely**: Output:
   - Target host & installed path (symlink vs copy vs transpiled file)
   - Active runtime tier (`Full-Loop` or `Draft-Only`)
   - Pinned `dsl_version` and `source_bundle_sha256`
   - Smoke test result (`PASS` / `FAIL` with exact reason).
