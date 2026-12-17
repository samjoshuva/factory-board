# Releasing

A release is one tag. The app updates itself from the release's `latest.json`, so every release has to be built and signed by the workflow, never by hand.

## Cut a release

1. Set the version in `package.json` (for example `0.1.0-beta.3`). It is the only place the version is written; `src-tauri/tauri.conf.json` reads it from there.
2. Commit, merge to `main`, then tag the merge: `git tag v0.1.0-beta.3 && git push origin v0.1.0-beta.3`.
3. `.github/workflows/release.yml` checks the tag matches `package.json`, runs `cargo test`, builds the Apple silicon app, signs the update, and attaches to the GitHub release: the `.dmg`, the update archive (`.app.tar.gz`), its `.sig`, and `latest.json` (version, notes, signature, download address). The notes are the commit titles since the previous tag.
4. Installed apps find `https://github.com/samjoshuva/factory-board/releases/latest/download/latest.json` and offer the update. The release must not be marked as a pre-release or a draft, or that address does not find it.

Pull requests run `cargo test` and `pnpm build` (`.github/workflows/ci.yml`).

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
2. Publish a release signed with the new key, and put its `.dmg` on the website.
3. Tell everyone to download it once by hand. From that version on, updates work again.

If the key is only leaked, not lost, do the same at once and delete the old secrets.
