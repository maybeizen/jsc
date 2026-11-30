# Add Git Workflow Rule

## Summary

Created an always-active project-level agent rule at `.agents/rules/git-workflow.md` enforcing that new features are pushed to the `dev` branch, developed with regular commits, and that every new commit follows Conventional Commits v1.0.0.

## Rationale

Standardize branch usage, incremental commit practices, and commit message formatting across all agent work in the project.

## Affected files

- Created: `.agents/rules/git-workflow.md`

## Verification

- Confirmed file creation succeeded via `write_file`. No build or test suite was run (markdown rule file only).

## Outstanding issues

- None.
