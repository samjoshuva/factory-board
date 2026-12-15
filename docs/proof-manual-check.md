# Manual check: the board's browser

The engine tests use a fake browser and a fake served app. These steps check the real ones.

## Install

1. `pnpm tauri dev`. Open Settings (the Orchestrator's settings dialog) and find "Screenshot browser".
2. It reads "Not installed". Press Install. It reads "Downloading", then "Installed <version>" with the path under
   the app data folder (`browser/<version>/`). A failed download shows its reason in the dialog.
3. Restart the app: it still reads Installed.

## Serve and capture

1. In a project, add a recipe with no `capture`:

   ```toml
   [[proof.screenshot]]
   name = "home"
   url = "http://localhost:{port}/"
   serve = "pnpm dev --port {port} --strictPort"
   ready_url = "http://localhost:{port}/"
   ```

2. Run Proving on a Card whose plan asks for UI proof. Expect four PNGs (before and after, light and dark) in the
   Card's proof folder at the phone viewport.
3. Afterwards, `lsof -i :<42000 + card number>` shows nothing: the server and its children were stopped.
4. Set `ready_url` to a port nothing listens on and run Proving again. The Card stops in Needs you with an
   environment failure that names the URL and a Fix, no retry is spent, and no process is left running.
5. Rename the browser folder (or use a fresh app data folder) and run Proving: the failure says "Install the browser
   in Settings".

## Login

1. Add a login to the recipe, for an app with a Postgres database and a JSON login endpoint:

   ```toml
   [[proof.screenshot.login]]
   sql = "insert into users(email) values ('a@b.c')"

   [[proof.screenshot.login]]
   request = "http://localhost:3000/api/login"
   body = '{"email":"a@b.c"}'
   ```

2. Run Proving. The screenshot shows the signed-in page. The SQL ran on the Card's own database, not a shared one.
3. Point `request` at `https://example.com/`: the project file is refused with a message about localhost.
