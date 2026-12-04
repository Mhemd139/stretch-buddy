<p align="center">
  <img src="src-tauri/icons/128x128.png" width="72" height="72" alt="">
</p>

<h1 align="center">Stretch Buddy</h1>

<p align="center">
  A tiny Windows app that pops up every 20 minutes and gets you to stretch.<br>
  No account, no tracking. Everything stays on your PC.
</p>

<p align="center">
  <a href="https://github.com/Mhemd139/stretch-buddy/releases/latest/download/Stretch-Buddy-setup.exe"><b>Download for Windows</b></a>
  &nbsp;·&nbsp;
  <a href="#google-calendar-optional"><b>Add your Google Calendar</b></a>
</p>

<p align="center">
  <a href="https://github.com/Mhemd139/stretch-buddy/actions/workflows/ci.yml"><img src="https://github.com/Mhemd139/stretch-buddy/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="License: MIT"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4" alt="Windows 10 and 11">
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/hero-dark.webp">
  <img src="assets/hero-light.webp" alt="Stretch Buddy's settings window, and the reminder card in the corner of the screen with the mascot, an exercise and a Start button">
</picture>

## What it does

- **A nudge every 20 minutes:** a small card slides into the corner with one exercise. Chin tucks, a neck side stretch, a back arch and a short walk take turns.
- **Start, and it counts for you:** a timer and a progress bar run the exercise, then the buddy cheers and tells you how many you've done today.
- **Never in the way:** the card never takes your keyboard focus, and the reminder is skipped while you've been away from the PC for 5 minutes or more.
- **Your call:** snooze a card for 10 minutes, pause for an hour from the tray, turn the sounds off, or pick one of 6 spots on the screen.
- **Meeting warnings (optional):** connect Google Calendar and it warns you 15 minutes before each event.
- **Private:** no account and no analytics. It makes no network requests at all unless you connect a calendar.

## Install

1. Download **[Stretch-Buddy-setup.exe](https://github.com/Mhemd139/stretch-buddy/releases/latest/download/Stretch-Buddy-setup.exe)**.
2. Open it. The installer isn't code-signed, so Windows SmartScreen says it "protected your PC": click **More info → Run anyway**.
3. A welcome card says hi. From then on Stretch Buddy lives in the tray by the clock and starts with Windows.

To check that your download is the real one, compare its SHA-256 with the release notes, see [Verifying a download](SECURITY.md#verifying-a-download).

To uninstall: **Settings → Apps → Installed apps → Stretch Buddy → Uninstall**.

## Use it

| Where | What you can do |
|---|---|
| **The card** | **Start** the exercise, or **Snooze** it for 10 minutes |
| **Tray icon, click** | Open settings |
| **Tray icon, right-click** | **Settings** · **Stretch now** · **Pause 1 hour** · **Quit** |
| **Settings** | Turn reminders and sounds on or off, choose where the card appears (click a spot to preview it), connect your calendar, start with Windows, **Stretch now** |

## Google Calendar (optional)

Downloads from Releases don't include calendar support. It needs a Google sign-in client, and each one belongs to someone's Google Cloud project, so you build the app once with your own.

<details>
<summary><b>Build it with your own Google client</b></summary>

1. In [Google Cloud](https://console.cloud.google.com), create a project and enable the **Google Calendar API**.
2. Set up the OAuth consent screen and add the scope `https://www.googleapis.com/auth/calendar.events.owned.readonly`.
3. Create an OAuth client of type **Desktop app**.
4. Set the client ID and secret, then build (see [Development](#development) for what to install first):

```powershell
$env:GOOGLE_CLIENT_ID = "…apps.googleusercontent.com"
$env:GOOGLE_CLIENT_SECRET = "…"
npm ci
npx tauri build
```

5. Install `src-tauri/target/release/bundle/nsis/Stretch Buddy_…_x64-setup.exe`, open settings and click **Connect**.

The ID and secret are compiled into your build only. Never commit them. While your consent screen is unverified, Google shows "Google hasn't verified this app" (click **Advanced → Go to …**) and allows up to 100 users.

</details>

## Privacy

- Your settings and today's count stay in `%LOCALAPPDATA%\com.stretchbuddy.app`. Nothing is uploaded.
- Without a calendar, the app makes no network requests.
- With a calendar, it talks only to Google: it reads the next 24 hours of your main calendar, every 15 minutes. It keeps your Google sign-in encrypted with Windows DPAPI, so only your Windows account can read it, and **Disconnect** revokes it at Google.
- Event titles are shown on the card as plain text and never leave your PC.

## Limits

- Windows 10 and 11 only.
- The card appears on your main screen.
- The 20-minute interval and the 4 exercises are fixed. Change them in the code, see [Make it yours](#make-it-yours).
- All-day events and events you declined don't get a warning.
- The installer isn't code-signed yet, so SmartScreen warns on install.

## Troubleshooting

- **"Windows protected your PC":** click **More info → Run anyway**. It's the unsigned installer, see [Verifying a download](SECURITY.md#verifying-a-download).
- **The card never shows up:** open settings and check that **Stretch reminders** is on. The reminder is skipped while you're away from the PC, and **Pause 1 hour** delays it. Right-click the tray icon → **Stretch now** to test.
- **No sound:** turn on **Sounds** in settings, and check the Windows volume.
- **No calendar section in settings:** downloads don't include it, see [Google Calendar](#google-calendar-optional).
- **"Connection lost. Connect again.":** Google ended the sign-in (for example after a password change). Click **Connect** again.
- **"Your settings file was damaged":** Stretch Buddy kept a copy as `settings.json.bad` and started with defaults.
- **Something else:** [open an issue](https://github.com/Mhemd139/stretch-buddy/issues).

## How it works

```mermaid
flowchart LR
  tray[Stretch Buddy in the tray] -->|every 20 min, if you're at the PC| card[Reminder card]
  card -->|Start| timer[Timer and progress bar] --> done[Cheer and today's count]
  card -->|Snooze| tray
  cal[Google Calendar, optional] -->|every 15 min, next 24 h| tray
  tray -->|15 min before an event| warn[Meeting card]
```

It's a [Tauri 2](https://tauri.app) app: a small Rust program runs the tray, the timer and the calendar sync, and two web pages draw the card and the settings window.

## Make it yours

- **Mascot:** replace the 7 images in [`src/poses`](src/poses) (`wave`, `chin-tuck`, `neck-stretch`, `back-arch`, `walk`, `done`, `snooze`) with transparent WebP files, 294×390.
- **Exercises and lines:** edit `EXERCISES` and the text in [`src/index.html`](src/index.html).
- **Sounds:** replace the 4 files in [`src/sounds`](src/sounds).

Only use art and sounds you have the rights to.

## Development

You need [Rust](https://rustup.rs) (stable, MSVC) and [Node.js](https://nodejs.org) 22 or newer.

```powershell
npm ci
npx tauri dev                    # run it, reloads on change
node scripts/check-html.mjs      # syntax-check the pages' scripts (CI runs it too)
npx tauri build                  # installer in src-tauri/target/release/bundle/nsis
```

| Path | What's there |
|---|---|
| [`src/index.html`](src/index.html) | The card: exercises, lines, timer |
| [`src/settings.html`](src/settings.html) | The settings window |
| [`src-tauri/src/main.rs`](src-tauri/src/main.rs) | Tray, reminder clock, idle check, windows, settings file |
| [`src-tauri/src/calendar.rs`](src-tauri/src/calendar.rs) | Google sign-in and calendar sync |

**Releasing:** push a tag like `v2.1.0`. GitHub Actions builds the installer, adds its SHA-256 and creates a draft release to review and publish.

See [SECURITY.md](SECURITY.md) to report a vulnerability privately.

## License

[MIT](LICENSE). The mascot, icon and sounds were made for this project. The fonts keep their own licenses, see [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
