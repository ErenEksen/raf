# 0008 Few dependencies

**Decision.** Raf depends on gtk4 (with glib and gio), glib-unix for one file descriptor source, async-channel for worker results and toml_edit for reading and editing the config while keeping comments. Nothing else at run time.

**Why.** Every dependency is code that must build on every distribution, be audited and be updated. The ones above are either the platform itself or small and hard to replace correctly.

**Revisit if** a feature needs something the platform cannot do; add it with a note here.
