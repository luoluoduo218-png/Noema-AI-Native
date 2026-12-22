# Adapter: IDE Single-File Rules & Shell-less Chat Agents

Use this adapter for **Cursor (`.mdc`)**, **Windsurf**, **`AGENTS.md`**, **GitHub Copilot**,
or **Web Chat / Custom Gems / Projects** that cannot traverse relative `references/` directories.

## 1. Transpilation Rules

1. **Preserve Core Semantics**: Include 100% of:
   - The planning, DSL boundary, and validation sections of `SKILL.md`
   - The visual anchor, pacing, audience calibration, and relevant domain guidance in `references/pedagogy-patterns.md`
   - The template and macro forms relevant to the lesson in `references/template-macro-map.md`
   - The current syntax and stage boundaries in `references/dsl-quickref.md`
   - The relevant diagnostic guidance and overload circuit breaker in `references/overload-repair.md`
2. **Runtime Tier Trimming**:
   - If the target host has **no shell** (e.g., Web Chat), set `runtime_tier: Draft-Only`,
     omit `noema compile` CLI invocations, and report the deliverable as an uncompiled draft.
3. **Host-Specific Wrappers**:
   - **Cursor (`.cursor/rules/noema-pedagogy.mdc`)**:
     ```yaml
     ---
     description: Design and author Noema (RFC-003) mathematical explainer animations and Pedagogical Plans.
     globs: ["**/*.noema", "**/*.plan.yaml"]
     alwaysApply: false
     ---
     ```
   - **Web Chat / Gem / Custom Instructions**: Remove YAML frontmatter; start directly with
     `# Role: Noema Pedagogical Planner (dsl_version = "0.2", Draft-Only)`.
4. **Mandatory Drift-Tracking Stamp**:
   Place this comment block at the very top (or right below frontmatter):
   ```yaml
   <!--
   transpiled_from: noema-pedagogy <version from manifest.yaml>
   dsl_version: "0.2"
   source_bundle_sha256: <copy bundle_sha256 from manifest.yaml>
   runtime_tier: Draft-Only
   -->
   ```
