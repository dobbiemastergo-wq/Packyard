# Releasing Packyard

Installed copies of Packyard look at the newest release here on GitHub. When its version is higher than theirs, they download it and show an **Update Packyard** button.

## Once: make the signing key

Packyard only installs updates signed with our key. **If the key is lost, installed copies can never update again**, and everyone has to download a new installer by hand. If someone else gets it, they can sign fake updates.

1. Open PowerShell on Windows and paste this line. It makes the key, puts it on your clipboard and opens the right page on GitHub.

   ```powershell
   irm https://raw.githubusercontent.com/dobbiemastergo-wq/Packyard/main/scripts/make-signing-key.ps1 | iex
   ```

2. On that page, name the secret `TAURI_SIGNING_PRIVATE_KEY`, paste the key and click **Add secret**. Then press Enter in PowerShell.
3. The public key is now on your clipboard. It goes in `src-tauri/tauri.conf.json` as `plugins.updater.pubkey`.
4. Back up the `Modwright signing key` folder from your documents somewhere private. Never put the private key in this repository or in a message.

## Each release

1. Bring the README, the website and their pictures up to date with everything since the last release. `git log --no-merges --oneline v<last version>..main` lists it, and [CONTRIBUTING.md](CONTRIBUTING.md#keep-the-website-and-readme-current) says how.
2. Raise `version` in `Cargo.toml`, write what's new in `release-notes/<version>.md`, give the pull request the `full tests` label, and merge it once those pass. An update needs a higher version than the one people have. Players see the text as it is written, on GitHub and in the app, so use plain sentences and lists. End each file with: "Packyard is not an official Minecraft product. It is not approved by or associated with Mojang or Microsoft."
3. Under **Actions**, open **Release** and choose **Run workflow**.
4. Try the installer in the [draft release](https://github.com/dobbiemastergo-wq/Packyard/releases), then publish the draft. Publishing sends the update to everyone.
