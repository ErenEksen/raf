# 0006 One places model shared by every window

**Decision.** The sidebar's places, network locations and devices live in three `gio::ListStore`s owned by the service. Each window binds its sidebar to the same stores. The stores rebuild on volume monitor, mount table and bookmark changes, coalesced into one idle callback, and only replace a list whose contents changed.

**Why.** Building the lists per window would repeat the volume monitor queries on every open and connect a set of signal handlers per window that must be disconnected when it closes. With shared stores a window adds no handlers to long-lived objects: `ListBox::bind_model` drops its binding when the window is disposed. A 300-window soak keeps file descriptors, threads and live objects flat.

**Revisit if** windows need different sidebars.
