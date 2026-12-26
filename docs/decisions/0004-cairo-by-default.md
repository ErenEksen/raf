# 0004 Draw with cairo by default

**Decision.** The service runs GTK's cairo renderer unless `service.renderer` or `GSK_RENDERER` says otherwise.

**Why.** Measured on an RTX 3060: cairo idles at 40 MB and stays flat through 200 windows and 500 folder switches; the GL renderer idles at 127 MB, settles at 239 MB, and keeps a GPU context alive in the driver. At 1920×1080 both draw a frame in about 2 ms. A file manager is mostly still lists, so the GPU's speed buys little and its memory and driver surface cost a lot.

**Cost.** At 3840×2160 cairo's worst frame while paging fast reached 19 ms, against 12 ms for GL. On 4K or very high refresh screens `gl` is the better choice, and the docs say so.

**Revisit if** most users run 4K, or GTK's GL renderer stops holding the extra memory.
