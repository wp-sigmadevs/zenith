## Zenith @VERSION@ for macOS

Zenith is an editor built on [Zed](https://github.com/zed-industries/zed), aimed at PHP, JavaScript, WordPress and Laravel development. It is free software under the GPL; see [LICENSE-GPL](https://github.com/zed-industries/zed/blob/main/LICENSE-GPL), [LICENSE-AGPL](https://github.com/zed-industries/zed/blob/main/LICENSE-AGPL) and [LICENSE-APACHE](https://github.com/zed-industries/zed/blob/main/LICENSE-APACHE) for the upstream licences it includes. Thanks to the Zed authors for the foundation.

@NOINTEL@ **Apple Silicon (M1 and newer) only.**
@INTEL@ **Apple Silicon (M1 and newer):** download `Zenith-@VERSION@-aarch64.dmg`. **Intel Macs:** download `Zenith-@VERSION@-x86_64.dmg`. Both need macOS 12 or newer.

@BETA@ **The Intel build is a beta:** nobody has confirmed it on a real Intel Mac yet.

@CHANGELOG@

### Not notarised

This build is ad-hoc signed and **not notarised by Apple**, so macOS Gatekeeper will warn the first time you open it. Only install it if you trust this repository.

### Verify the download

Check where the file came from (needs the [GitHub CLI](https://cli.github.com)). This proves the DMG was built by this repository's release workflow:

```sh
gh attestation verify Zenith-@VERSION@-aarch64.dmg --repo @REPO@ --signer-workflow @REPO@/.github/workflows/build-mac-dmg.yml
@INTEL@ gh attestation verify Zenith-@VERSION@-x86_64.dmg --repo @REPO@ --signer-workflow @REPO@/.github/workflows/build-mac-dmg.yml
```

Then check the file is intact. The SHA-256 only proves the download is not corrupted; it does not prove who built it.

```sh
shasum -a 256 -c Zenith-@VERSION@-aarch64.dmg.sha256
@INTEL@ shasum -a 256 -c Zenith-@VERSION@-x86_64.dmg.sha256
```

@NOINTEL@ It should print `Zenith-@VERSION@-aarch64.dmg: OK`.
@INTEL@ Run the lines for the file you downloaded. It should print that file's name followed by `: OK`.

### Install

@NOINTEL@ 1. Open `Zenith-@VERSION@-aarch64.dmg`.
@INTEL@ 1. Open the DMG you downloaded.
2. Drag **Zenith** into **Applications**.
3. Open **Zenith** once. macOS will block it. Then open **System Settings > Privacy & Security**, scroll down to the message that Zenith was blocked, click **Open Anyway** and confirm.

If that does not work, remove the quarantine flag and open Zenith again:

```sh
xattr -dr com.apple.quarantine /Applications/Zenith.app
```
