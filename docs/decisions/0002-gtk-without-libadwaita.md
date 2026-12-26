# 0002 GTK 4 without libadwaita

**Decision.** Raf uses gtk4-rs directly and styles itself with its own CSS and theme tokens.

**Why.** libadwaita brings its own stylesheet, layout rules and a fixed look that fights user theming, and Raf's theme is meant to be set completely from `config.toml`. It also adds start-up cost and a second dependency that has to match GTK's version.

**Revisit if** Raf needs adaptive phone layouts or libadwaita-only widgets.
