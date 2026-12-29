<img src="brand/mark.svg" width="96" align="right" alt="">

# Svitlo

[Українська](README.uk.md) · [English](README.en.md) · [Русский](README.ru.md)

An indicator on the Windows 10/11 taskbar that shows how long is left until the power goes off or comes back. Covers the Poltava region of Ukraine.

## Installation

1. Download [Svitlo.exe](https://github.com/n1xeooo/svitlo/releases/latest/download/Svitlo.exe) to a folder of its own, such as `C:\Svitlo`.
2. Run it. The file is not digitally signed, so Windows may show a warning: “More info” → “Run anyway”.
3. Click the indicator next to the clock, open the settings and choose your queue.

## What the taskbar shows

| Indicator | Meaning |
| --- | --- |
| 🟡 `8h 24m` | power is on, counting down to the outage |
| 🔴 `1h 25m` | power is off, counting down to its return |
| 🟡 `> 3h` | no change until the published schedule ends |
| `!` before the time | emergency outages, the schedule may not apply |
| grey dot | no data |

A normal-size taskbar also shows a second line with the time of the change, such as “until 09:00”.

## Settings

- queue, language, theme (same as Windows, light, dark);
- schedule refresh interval: from 3 to 60 minutes, 5 by default;
- start with Windows;
- notifications a chosen time before the power goes off or on, and about emergency outages: all together or one by one;
- update check. The app also checks every 2 minutes by itself and installs updates.

The countdown follows the schedule: the app does not know about unplanned outages. Without internet it shows the last saved schedule. Settings are kept in `svitlo.json` next to the app.

## Building

```
cargo test
cargo build --release
```

You need Rust and `windres` (MinGW) or the Windows SDK. The key of the reserve source is taken from the `SVITLO_API_KEY` variable at build time; the app works without it too.

To release: change `version` in `Cargo.toml`, commit, tag `v<version>` and push both. GitHub Actions builds and publishes the app.
