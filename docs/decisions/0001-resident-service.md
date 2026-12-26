# 0001 A resident service with a spare window

**Decision.** The first `raf` becomes a GApplication service that stays after its last window closes. It keeps one window built, realized and hidden. Later `raf` calls are a thin D-Bus call that asks the service to show that window.

**Why.** Starting GTK, loading the icon theme and building a window costs 60 to 200 ms. A file manager is opened many times a day, often from other apps through "Show in folder", so that cost is paid again and again. Keeping it paid in advance makes every open about 25 ms.

**Cost.** About 55 MB of memory held while idle, and window state must survive being reused, so a window is reset when it is shown rather than rebuilt.

**Revisit if** GTK cold start drops near 30 ms, or idle memory becomes a real complaint.
