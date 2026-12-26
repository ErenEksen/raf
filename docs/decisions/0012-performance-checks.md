# 0012 Check performance by counting, not timing

CI machines are shared and their clocks are noisy, so a check that fails when something takes longer than N milliseconds fails at random and gets ignored. Raf's performance checks measure things that only change when the code does.

**CPU work is counted in instructions.** `perf.rs` holds a few workloads on the paths that matter for a big folder: sorting 50,000 entries, merging them in the batches a listing arrives in, filling the list model, and checking a full config. `nix build .#perf-counts` runs each under callgrind, counting only inside the workload function. The compiler and valgrind are pinned by `flake.lock`, so the counts are the same on every machine; three of the four are identical run to run and the config check moves by about a hundred instructions in twenty million. `checks.perf` compares them with `perf/baseline` and fails when one is more than 3% higher. When a change is meant to cost more, or saves something, update the baseline in the same commit: `nix build .#perf-counts && cp result perf/baseline`.

**Memory is checked by leaving windows behind.** `checks.soak` runs the built service in a headless sway inside the build sandbox, opens and closes 300 windows, and fails when the service grows by more than 2 KB per window after a warm-up of 50, when a closed window is still alive in the census, or when GTK prints a critical. The tab label leak in [0009](0009-notebook-tab-labels.md) left about 7 KB per window and fails it; a clean build leaves under 200 bytes.

Start-up and frame times are still measured with `RAF_TIMING_LOG` by hand, on a real machine, before a release.
