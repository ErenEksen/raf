# 0005 One settings registry

**Decision.** Every setting, key binding and theme token is declared once, in `src/config/settings.rs`, `src/config/keys.rs` and `src/config/theme.rs`, with its type, range, default and one-line summary. Reading the file, `raf config check`, `get`, `set`, `template` and the theme CSS are all derived from that registry. Tests fail when `docs/CONFIG.md` or the guide site miss a key.

**Why.** A setting described in four places drifts in four directions. One table keeps the parser, the checker, the template and the documentation in step.

**Revisit if** settings need per-folder or per-window scopes, which the flat registry does not model.
