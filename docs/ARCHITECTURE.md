# Architecture
Now: `crates/firmware` (catalog, download), no unsafe code. Later crates are added when they have real code.

Runtime direction, from the public iDroid README: iOS arm64 code runs natively as Linux processes; a userspace kernel traps system calls with seccomp and implements BSD, Mach IPC and IOKit; Metal is translated to Vulkan. Feasibility on a given device needs testing.

iDroid is GPL-3.0. Copying its code makes RustDroid GPL-3.0; otherwise follow a clean-room rule. Apple firmware is never committed; Apple's license terms apply to it.
