# 0011 Safe change and data safety for a desktop program

Several common rules for services (staged rollouts, migrations, transactions, replication, retries) have a desktop counterpart. These are Raf's.

**Config stays compatible.** A config file that worked keeps working. An unknown key is a warning, never an error. A renamed setting keeps reading its old name with a warning for at least one release. An invalid file never replaces the last good settings in a running service.

**Rollback is one step.** Every release is tagged and built by Nix, so going back is `nix profile rollback`, a pinned `github:erencanucarr/raf/<tag>`, or the previous generation. The service reads nothing that a newer version wrote in a way an older one cannot.

**Writes are atomic.** Raf writes a file by writing a temporary file next to it and renaming it over the original, so a crash leaves either the old file or the new one. `raf config set` does this today. File operations follow the same rule ([0013](0013-file-operations.md)): copy to a temporary name and rename on success, move to the trash instead of deleting, and keep enough to undo the last operation.

**Failures stay contained.** Nothing that touches a folder or a mount runs on the interface thread ([0003](0003-io-off-the-interface-thread.md)). Mount attempts have a timeout that pauses while a password dialog is open. Retries happen at one layer only, the user: Raf reports a failure in the status bar and the log and does not retry on its own, so a slow server is not hit again and again.

**Revisit if** Raf gains anything that stores state of its own beyond the config file, such as a database of thumbnails or tags; that state then needs versioning and a tested way to rebuild it.
