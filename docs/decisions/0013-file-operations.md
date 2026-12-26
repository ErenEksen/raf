# 0013 File operations run on a worker and never leave half a file

Copy, move, link, trash and their undo live in `src/operations`. The interface hands a `Request` to `Operations::start`, which runs it on its own thread and sends progress, conflicts and the final `Report` back over a channel. Nothing that reads or writes file data runs on the interface thread ([0003](0003-io-off-the-interface-thread.md)).

**Copies are atomic.** A file is copied to `.name.raf-partial` in the destination and renamed over the final name only when it is complete. A folder is built the same way under a partial name and renamed at the end. Cancelling or failing removes the partial, so the destination holds either nothing or the whole thing.

**A move deletes last.** A move tries a rename first. When the source and destination are on different drives, it copies as above and deletes the source only after the copy succeeded.

**The default action follows the drive.** Same drive moves, another drive copies, as in Nautilus, Thunar and Dolphin. Ctrl copies, Shift moves, Ctrl+Shift links, and a right-button drag asks. A drop of a folder into itself or one of its own subfolders is refused while hovering and again in the worker.

**Conflicts are the user's.** The worker stops at a taken name and asks: replace, skip, keep both (a numbered name) or, for two folders, merge. An answer can cover the rest of the operation.

**Undo is one step at a time.** Each finished operation pushes what it takes to reverse it: copies and links go to the trash, moves go back, trashed files are restored from `trash:///` by their original path. The stack keeps 20 steps.

**Revisit if** Raf gains copy and paste or rename; they go through the same `Request` and must not grow a second path.
