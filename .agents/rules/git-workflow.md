---
trigger: always_on
---

# Git Workflow

- **Target branch:** Every new feature must be pushed to the `dev` branch.
- **Commit cadence:** Make regular, logical commits throughout feature development rather than a single large commit at the end.
- **Commit messages:** Every new commit MUST follow [Conventional Commits v1.0.0](https://www.conventionalcommits.org/en/v1.0.0/):
  - Format: `<type>[optional scope][optional !]: <description>`, with optional body and footers (e.g., `BREAKING CHANGE: <description>`).
  - Use standard types (`feat`, `fix`, `docs`, `style`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`, `revert`).
