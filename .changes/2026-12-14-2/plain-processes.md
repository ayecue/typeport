---
rs/duplex-driver-process: minor
---

The host starts plain processes, processes without a duplex transport: `Command::spawn_plain` returns a `PlainProcess` whose standard output lines go to a callback, with standard input null and the same environment, standard error, tree kill, exit and kill on drop as a worker. `Command::hide_window(true)` starts a program without a console window on Windows (`CREATE_NO_WINDOW`); other systems open none. `ProcessThread::start` runs a worker the host started itself, through `Process::from_parts`, on a thread of its own.
