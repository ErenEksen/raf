# 0016 Compress and convert hand the work to command-line tools

Archives and conversions are done by programs that already do them well: bsdtar (or GNU tar) for zip and tar archives, 7-Zip for `.7z` and passwords, ImageMagick for images, pdftoppm for PDF pages and LibreOffice for documents. Raf builds their arguments in `src/operations/tools.rs` and runs them as a `Kind::Compress` or `Kind::Convert` request on the operations worker ([0013](0013-file-operations.md)), so progress, stop, undo and the selection of the result work as for a copy.

**No new libraries.** Linking libarchive, libheif or poppler would add build dependencies for what is a rare action ([0008](0008-dependencies.md)). A missing program only greys out its menu entry.

**Output is atomic.** The tool writes to a `.name.raf-partial` file or folder next to the result, which is renamed when the tool exits successfully. Stop kills the tool and removes the partial.

**Names are never parsed as options.** Archive members come after `--`; ImageMagick gets `filename:literal=true` and an explicit format prefix; 7-Zip gets `-spd` so `*` and `?` in names stay literal. Passwords reach 7-Zip on standard input, never in the argument list that other users can read in `/proc`.

**The Nix package carries the tools.** They are appended to `PATH` in the wrapper, so a tool the user installed still wins. LibreOffice is left to the user because of its size. The Arch package lists them as optional dependencies.

**Revisit if** extracting archives is added; it should go through the same tools and the same partial-then-rename path.
