# Security policy

## Reporting a vulnerability

Please don't open a public issue. Use GitHub's private reporting instead: the **Security** tab of this repo → **Report a vulnerability**.

Include what you found, how to reproduce it, and what an attacker could do with it. You'll get a reply within 7 days.

## Supported versions

Only the latest release gets security fixes.

## Verifying a download

Installers are built only by GitHub Actions from a tagged commit. Each release lists the installer's SHA-256 and has a build attestation. To check one:

```
gh attestation verify Stretch-Buddy-<version>-setup.exe -R Mhemd139/stretch-buddy
```

If that fails, don't run the file.
