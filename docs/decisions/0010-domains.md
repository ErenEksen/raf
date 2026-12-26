# 0010 Organize the code by domain, with private modules

**Decision.** `src` is split into domains, each a folder whose `mod.rs` makes a module public only when another domain uses it:

| Domain | Holds | Public to the rest |
|---|---|---|
| `folder` | listing, batching, the folder cache, file monitors, workers, sorting, the list model | `entry`, `entry_list`, `entry_object`, `folders`, `sorting` |
| `places` | the sidebar's model and mount attempts | `Places`, `mounting` |
| `ui` | windows, tabs, views, the sidebar widget, icons, type-ahead, styles | `window`, `location`, `styles` |
| `service` | the GApplication, the launcher, FileManager1, the runtime, config reload, the renderer choice | `app`, `launcher`, `renderer`, `runtime` |
| `config` | the settings, key and theme registries, palettes, checking, editing, the template | `check`, `edit`, `palettes`, `settings`, `store`, `template` |
| `diagnostics` | the log, timing marks, live-object counts | `log`, `timing`, `census` |
| `locale` | the translation catalogs, the `.po` reader, the language choice | `tr`, `tr_n`, `fill`, `heading`, `set_language` |
| `cli` | the `raf` subcommands | `parse` |

**Why.** A reader looking for how folders load should find it in one place, and a change to the listing machinery should not be able to reach into window code or the other way round. Private modules let the compiler refuse such reaches: `ui` cannot call `folder::listing` or `folder::workers`, it goes through `folders` and the list model.

**How to change it.** Make a module public in its domain's `mod.rs` only when another domain needs it, and prefer adding a function to an already public module over opening a new one.

**Revisit if** a domain grows past about 15 files, or two domains keep needing each other's internals, which means the line between them is in the wrong place.
