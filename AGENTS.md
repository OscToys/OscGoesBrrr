# Repository Agent Notes

## Config Policy
- Use `upgradeConfig` and the existing plugin upgrade hooks for versioned JSON migrations.
- Keep `Config` schema strict and explicit.
- If `config.json` is invalid, surface the error and block saving instead of auto-healing unknown shapes.

## Typecheck Routine
- Use `pnpm run typecheck` for routine verification (main, preload and frontend).
- For `pnpm` commands that need network access (install/add/up/outdated/audit, etc.), request escalated permissions immediately so approval is prompted right away.
- For local/offline `pnpm` commands (for example `pnpm run typecheck`), run in sandbox by default.

## Event Emitters
- Always use `TypedEventEmitter` for typed event emitters instead of extending raw `EventEmitter` with manual typed overloads.

## React Data Flow
- Prefer passing atoms over plain derived props when the value is shared state and can be consumed directly where needed.
- Avoid drilling non-local reactive data through multiple component layers; use atom/context composition so components subscribe to only what they read.
