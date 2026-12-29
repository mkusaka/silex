# Read-only system tools

## Monitor

`silex monitor` prints a JSON snapshot. The process list contains at most 64 entries ordered by resident memory, with executable names and process IDs. No process arguments or environment variables are returned.

Linux takes two reads of CPU and network counters about 120 ms apart. The CPU figure is busy time as a percentage of total scheduler ticks. Network rates exclude loopback. Missing counters, resets and unusable sample intervals yield null. The memory figure uses total minus available memory. Process status reads are limited to the first 4,096 directory entries and 32 KiB per file.

The macOS implementation estimates total CPU usage from process percentages normalized to the number of logical CPUs. Memory usage counts all pages other than free pages. Windows uses CIM for processor load and visible memory, and working sets for individual processes. Each OS command has a five-second timeout and one MiB output cap. Network rates are currently Linux-only. These OS-specific readings can differ from Activity Monitor or Task Manager.

## Storage

`silex storage DIRECTORY` prints a JSON report with totals and the largest children. Unix reports allocated file blocks and logical lengths separately. Unix hard links count only once and attribution follows the first path encountered. The scanner stays on the root device and omits symlinks. Windows reports logical lengths and omits reparse points. Directory metadata is excluded.

The default limits are 100,000 entries, depth 32 and five seconds of traversal. The time limit is checked between directory entries, so slow filesystem calls may take longer. The result lists at most 512 top-level rows and 16 children of each. Totals include visited files outside those lists. Inspect `partial`, `skipped`, `links` and `duplicate_files` before comparing totals. A scan is a best-effort view of a changing filesystem.

Neither command modifies processes or files. Cleanup and uninstall are separate features.


## Desktop inspector

The Monitor samples while its view is displayed. CPU and memory charts retain up to 60 samples. Select Pause to stop scheduling new work, or enter a process name or ID to filter the current snapshot. Meter colors distinguish CPU and memory. Missing measurements produce a gap in the chart.

Storage waits for an explicit directory and Scan action. The result retains its original directory label even while editing the next path. The size bars compare each top-level entry against the full measured total. Expand a directory to inspect the largest child entries from the same scan.

Each tool owns one background job at a time. Workers return values through a channel and request a repaint when the result is available. The UI never waits for a worker to finish. Leaving a view stops further scheduling while an already-started job can complete.

## Processes

Open Processes for a read-only snapshot of the same 64 highest-resident-memory entries returned by Monitor. Refresh starts one background sample and keeps the last successful result visible while waiting. This panel does not sample periodically. The elapsed time describes the last successful sample.

Filter by name or part of a PID. Choose Resident memory, PID or CPU, then change the sort direction. CPU is shown only when the provider supplies per-process measurements (currently macOS and synthetic demo data). Missing CPU values sort last in both directions. Sorting and filtering apply only to the bounded sample. Processes outside the sample cannot be recovered by sorting.

Select a name to see the full name, PID, memory, available CPU and share of total system memory. A refreshed PID may refer to a new process. Selection never sends signals, starts programs or terminates tasks. Demo displays four fixed examples and does not start the sampling worker.
