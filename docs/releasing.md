# Releasing

A release is one tag. The app updates itself from the release's `latest.json`, so every release has to be built and signed by the workflow, never by hand.

## Cut a release

1. Set the version in `package.json` (for example `0.1.0-beta.3`). It is the only place the version is written; `src-tauri/tauri.conf.json` reads it from there.
2. Commit, merge to `main`, then tag the merge: `git tag v0.1.0-beta.3 && git push origin v0.1.0-beta.3`.
3. `.github/workflows/release.yml` checks the tag matches `package.json`, then builds, tests and signs on three machines at once. When all three are done, it publishes one GitHub release. If any of them fails, nothing is published. The notes are the commit titles since the previous tag.

| System | Download | What installed apps update from |
| --- | --- | --- |
| Mac, Apple silicon | `.dmg` | `Factory_aarch64.app.tar.gz` |
| Ubuntu 24.04 and later, x86_64 | `.deb` | The same `.deb`; Ubuntu asks for the person's password |
| Windows 11, x86_64 | `-setup.exe` | The same installer |

   `scripts/release-files.mjs` gathers these with their `.sig` files and writes the one `latest.json` for all three. It stops the release if any is missing.
4. Installed apps find `https://github.com/samjoshuva/factory-board/releases/latest/download/latest.json` and offer the update. The release must not be marked as a pre-release or a draft, or that address does not find it.

Pull requests run `cargo test` and `pnpm build` on all three systems (`.github/workflows/ci.yml`), and keep an Ubuntu package and a Windows installer on the run's page to try. Those two are not signed for updates.

## Try the release build without releasing

On GitHub, open **Actions**, **Release**, **Run workflow**. It builds and signs the same files from the branch you pick and keeps them on the run's page. Nothing is published.

## What is not signed by the system

The updater key below proves an update came from us. It is not Apple's or Microsoft's signature, so both systems warn on the first install: macOS needs **Open Anyway**, and Windows SmartScreen needs **More info**, then **Run anyway**.

## The updater key

The update is signed with a Tauri updater key. It is separate from Apple signing and costs nothing. The private key is never in the repo.

Set it up once:

1. `pnpm tauri signer generate -w ~/.tauri/factory-updater.key` and choose a password.
2. Add two repository secrets (Settings, Secrets and variables, Actions): `TAURI_SIGNING_PRIVATE_KEY` (the contents of the key file) and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.
3. Put the public key (the `.pub` file's contents) in `src-tauri/tauri.conf.json` as `plugins.updater.pubkey`, replacing the placeholder, and release.

The public key is in the config. A build signed with any other key cannot be verified by installed apps: they say so and stay as they are.

## If the key is lost

Apps already installed trust only the old public key, so they cannot be updated by a release signed with a new one. There is no way around that.

1. Generate a new key pair as above, store the new secrets, and put the new public key in the config.
2. Publish a release signed with the new key, and point the website at it.
3. Tell everyone to download it once by hand. From that version on, updates work again.

If the key is only leaked, not lost, do the same at once and delete the old secrets.
