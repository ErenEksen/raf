# 0003 All folder I/O off the interface thread

**Decision.** Folder listings run on worker threads and arrive in batches over a channel. File monitors run on their own thread with their own main context. Leaving a folder cancels its listing. The interface thread never calls a blocking file system function on a folder the user opened.

**Why.** Any folder can be slow: a network mount, a sleeping disk, a folder with 100 000 entries. A file manager that freezes on one of them feels broken. Batches let the first rows appear in under 100 ms while the rest load.

**Cost.** Results arrive out of order with user actions, so every message carries a folder id and a generation, and stale ones are dropped.

**Revisit if** never; this is the core of the design.
