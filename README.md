# Stretch Buddy

A tiny Windows tray app that reminds you to stretch. Every 20 minutes a small card pops up in the corner of your screen with a quick exercise, a timer and a cheerful mascot. It can also warn you 15 minutes before your next Google Calendar meeting.

- 4 rotating exercises: chin tucks, neck side stretch, back arch, a short walk
- Skips the reminder when you've been away from the PC for 5+ minutes
- Never steals focus from what you're typing
- Snooze, pause for an hour, or choose one of 6 screen spots
- Light and dark theme, follows Windows
- No account, no telemetry. Everything stays on your PC.

Windows 10 and 11 only.

## Install

1. Download the latest `Stretch-Buddy-…-setup.exe` from [Releases](../../releases).
2. Run it. The installer isn't code-signed yet, so Windows SmartScreen will say it "protected your PC": click **More info → Run anyway**.
3. Stretch Buddy lives in the tray by the clock. Click its icon for settings.

To check that a download really came from this repo, see [Verifying a download](SECURITY.md#verifying-a-download).

## Build from source

You need [Rust](https://rustup.rs) (stable, MSVC) and [Node.js](https://nodejs.org) 22 or newer.

```
npm ci
npx tauri build
```

The installer lands in `src-tauri/target/release/bundle/nsis/`. For a dev run, use `npx tauri dev`.

## Google Calendar (optional, build it yourself)

Release builds don't include calendar support, because it needs a Google OAuth client and each one is tied to a person's Google Cloud project. To turn it on in your own build:

1. In [Google Cloud](https://console.cloud.google.com), create a project, enable the **Google Calendar API**, and set up the OAuth consent screen.
2. Add the scope `https://www.googleapis.com/auth/calendar.events.owned.readonly`.
3. Create an OAuth client of type **Desktop app**.
4. Set the client ID and secret as environment variables, then build:

```
$env:GOOGLE_CLIENT_ID = "…apps.googleusercontent.com"
$env:GOOGLE_CLIENT_SECRET = "…"
npx tauri build
```

They are compiled into your build only. Never commit them. Without them the calendar section is hidden.

While your consent screen is unverified, Google shows a "Google hasn't verified this app" warning (click **Advanced → Go to …**) and caps the app at 100 users.

The app reads only events you own, for the next 24 hours, and stores the sign-in token encrypted with Windows DPAPI. **Disconnect** revokes it at Google.

## Make it yours

- **Mascot:** replace the 7 images in `src/poses/` (`wave`, `chin-tuck`, `neck-stretch`, `back-arch`, `walk`, `done`, `snooze`). Use transparent WebP, 294×390.
- **Lines and exercises:** edit `EXERCISES` and the text in `src/index.html`.
- **Sounds:** replace the 4 files in `src/sounds/`.

Only use art and sounds you have the rights to.

## Security

Found a vulnerability? Please report it privately, see [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE). Fonts are under their own licenses, see [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
