---
trigger: always_on
---

# Agent Change Log

After completing any meaningful feature, fix, refactor, chore, or other project-changing task, every agent must create a new entry at `.agent-changes/<YYYY-MM-DD-HHMMSS>-<short-description>/README.md` before reporting completion.

## Required Sections

- **Summary:** What changed.
- **Rationale:** Why the changes were made.
- **Affected files:** Files created, modified, or removed.
- **Verification:** Tests, coverage, builds, and their actual results.
- **Outstanding issues:** Known limitations, failures, or remaining work.

## Requirements

- **Granularity:** Create one entry per cohesive completed task—not per file edit, tool call, commit, or message. Purely informational interactions do not require an entry.
- **Integrity:** Keep entries concise, factual, self-contained, and immutable. Never overwrite previous entries or fabricate verification results.
- **Swarm:** Each Swarm agent must independently document its completed work in a unique entry.
- **Completion gate:** Logging is required for task completion and must occur before reporting completion.
