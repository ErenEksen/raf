# 0007 Show mounts under /mnt from mountinfo

**Decision.** Besides GIO's volumes and mounts, the Devices section lists block devices mounted directly under `/mnt`, read from `/proc/self/mountinfo` and named by their file system label. Changes are picked up by polling that file's descriptor for `POLLPRI` on the main loop.

**Why.** GIO hides fstab mounts outside `/media`, `/run/media` and the home folder, but a data disk in `/mnt` is a common setup and users expect to see it. gio-rs 0.22 no longer exposes the unix mount API, and the mount table needs no thread or timer: the kernel marks the descriptor when the table changes.

**Revisit if** gio-rs gains `gio-unix` bindings we already depend on, or users want other paths shown.
