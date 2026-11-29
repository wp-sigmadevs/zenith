## Zenith @VERSION@ for macOS (Apple Silicon)

Zenith is an editor built on [Zed](https://github.com/zed-industries/zed), aimed at PHP, JavaScript, WordPress and Laravel development. It is free software under the GPL; see [LICENSE-GPL](https://github.com/zed-industries/zed/blob/main/LICENSE-GPL), [LICENSE-AGPL](https://github.com/zed-industries/zed/blob/main/LICENSE-AGPL) and [LICENSE-APACHE](https://github.com/zed-industries/zed/blob/main/LICENSE-APACHE) for the upstream licences it includes. Thanks to the Zed authors for the foundation.

**Apple Silicon (M1 and newer) only.** There is no Intel build yet.

### Not notarised

This build is ad-hoc signed and **not notarised by Apple**, so macOS Gatekeeper will warn the first time you open it. Only install it if you trust this repository.

### Verify the download

```sh
shasum -a 256 -c Zenith-@VERSION@-aarch64.dmg.sha256
```

It should print `Zenith-@VERSION@-aarch64.dmg: OK`.

### Install

1. Open `Zenith-@VERSION@-aarch64.dmg`.
2. Drag **Zenith** into **Applications**.
3. First launch: right-click (or Control-click) **Zenith** in Applications, choose **Open**, then **Open** again. If macOS still refuses, run:

```sh
xattr -dr com.apple.quarantine /Applications/Zenith.app
```
