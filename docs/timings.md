# Folder navigation timings

The question is whether keeping two Windows Shell views open saves time when you return to a folder. Both measurements use Rust Xplorer. These results say nothing about the speed of Microsoft's File Explorer, file copies, cold startup or other machines.

## Reproduce the test

Open a Windows desktop session and run the [timing test](../src/tests.rs) from the repository root.

```powershell
cargo test --release --locked navigation_timings -- --ignored --nocapture
```

The test creates two local folders, each containing 250 empty text files. It alternates between them by reopening the paths in one tab, then by switching between two loaded tabs. It discards two warm-ups per case and measures 21 operations. The clock stops when the message queue drains, the address matches and the folder view reports 250 items. Thumbnails can still be loading.

## Preview 1 results

One run on December 20, 2026, using Windows 11 x64 build 26300, Rust 1.100.1, the MSVC toolchain and a release build. The reopen case ran first. Filesystem caches, shell extensions, background activity and power settings can affect the results.

| Operation | Minimum | Median | Maximum |
| --- | ---: | ---: | ---: |
| Reopen path | 98.1 ms | 142.5 ms | 318.1 ms |
| Switch live tabs | 11.9 ms | 13.2 ms | 18.9 ms |

Sorted samples in microseconds, as printed by the test

```text
open
98087 101084 115050 117355 122969 126609 130100 134268 134965 141850 142468 147963 156782 163870 174240 203332 217849 218995 253941 278162 318095

switch
11922 12235 12365 12498 12770 12782 12933 12949 12971 12974 13229 13482 13635 13824 14283 14639 14738 16386 16857 17725 18931
```

A live tab retains its Windows view and consumes memory. The test does not measure that cost.
