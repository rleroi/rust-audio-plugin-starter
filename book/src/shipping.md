# Shipping your plugin

## Before the first release

1. **Put your name in `vendor.toml`.** It shows in every host's plugin list.
2. **Check the IDs.** In your plugin's `lib.rs`: `CLAP_ID` should start with a domain you
   own, reversed (`com.your-company.plugin-name`). `VST3_CLASS_ID` is 16 characters that
   were made up when the plugin was created. After the first release, neither may ever
   change: hosts find the plugin in saved projects by them.
3. **Set the version** in the root `Cargo.toml` (`[workspace.package]`), or per plugin.
4. **Delete what you do not ship**: the `examples` folder and its entries in
   `bundler.toml`.
5. **Run everything**: `cargo xtask ci` and `cargo xtask validate --strictness 10`.
6. **Test in real hosts.** The checklist is in [DAWs and troubleshooting](daws.md).

## Building installers

```sh
cargo xtask package my-plugin
```

puts into `target/dist`:

| System | Files |
|---|---|
| macOS | `<name>-<version>-macos-arm64.pkg`, an installer; and a `.zip` with the bundles |
| Windows | `<name>-<version>-windows-x64-setup.exe`, an installer (if [Inno Setup](https://jrsoftware.org/isinfo.php) is installed); and a `.zip` |
| Linux | `<name>-<version>-linux-x64.tar.gz` with the bundles and an `install.sh` |

The installers put the plugins into the system-wide plugin folders, so they ask for an
administrator password. The archives are for people who prefer to copy the bundles
themselves.

You get the files for the system you run the command on. For all three, let the release
workflow do it (below).

Name several plugins to put them into one installer; `--name` sets what it is called.
On macOS, `--universal` builds for Apple silicon and Intel in one.

## Releases from GitHub

The template comes with three workflows in `.github/workflows`:

| Workflow | Runs on | Does |
|---|---|---|
| `ci.yml` | every push and pull request | All checks, on macOS, Windows and Linux; builds every plugin and validates it |
| `release.yml` | a tag like `v1.0.0` | Builds the installers on all three systems and attaches them to a GitHub release |
| `docs.yml` | pushes to `main` | Publishes this book to GitHub Pages |

To release:

```sh
git tag v1.0.0
git push origin v1.0.0
```

The release is created as a draft. Look at it, try the installers, then publish it.

The release contains the plugins in `plugins/`, in one installer per system that is named
after your repository. If there are no plugins yet, it contains the examples. The
version in the file names is the one in `Cargo.toml`: set it before you tag.

## Signing

Unsigned plugins work, but the systems make it hard for your users:

- **macOS** refuses to load downloaded, unsigned plugins ("cannot be opened because the
  developer cannot be verified"). Users have to remove the quarantine flag by hand.
- **Windows** shows a SmartScreen warning for unsigned installers.

Plugins that you build yourself on your own computer are not affected.

Signing is switched on by setting environment variables for `cargo xtask package`. For
releases from GitHub, set them as secrets in your GitHub repository (Settings → Secrets
and variables → Actions) with the names below. Without them, the release is built unsigned.

### macOS

You need a paid Apple Developer account, and from it two certificates: "Developer ID
Application" and "Developer ID Installer".

| Secret | What |
|---|---|
| `MACOS_CERTIFICATES_P12` | Both certificates with their keys, exported as one `.p12` file, base64-encoded |
| `MACOS_CERTIFICATES_PASSWORD` | The password of that file |
| `MACOS_APP_IDENTITY` | For example `Developer ID Application: Your Name (TEAMID)` |
| `MACOS_INSTALLER_IDENTITY` | For example `Developer ID Installer: Your Name (TEAMID)` |
| `APPLE_ID`, `APPLE_TEAM_ID`, `APPLE_APP_PASSWORD` | For notarization: your Apple ID, team ID, and an app-specific password |

`cargo xtask package` then signs the bundles and the installer, sends the installer to
Apple for notarization and attaches the ticket. The same variables work on your own Mac.

### Windows

How you sign depends on where your certificate lives (a cloud service such as Azure
Trusted Signing, or a hardware token), so the template takes a command:

| Secret | What |
|---|---|
| `WINDOWS_SIGN_COMMAND` | A command line in which `{file}` stands for the file to sign |

For example: `signtool sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 /a "{file}"`.
It is run for every plugin binary and for the installer.

### Linux

Nothing to sign.

> The signing steps follow the documentation of Apple and Microsoft, but they have not
> been run with real certificates. The macOS installer is tested; the Windows installer
> and the Linux archive are first exercised by the release workflow. Expect to adjust
> details the first time.

## Licences

**Your code** is yours. The template itself is under MIT or Apache 2.0, at your choice:
you may use it for closed and commercial plugins.

**Dependencies** have licences of their own. `cargo xtask ci` checks them against
`deny.toml`, which allows the usual permissive licences and refuses copyleft ones (GPL),
because those would require you to publish your plugin's source. If you *want* to
publish under the GPL, allow it there.

**The plugin formats**:

- **CLAP** is MIT-licensed. Nothing to do.
- **VST3**: the plugin talks to hosts through the `vst3` crate (MIT or Apache 2.0),
  bindings generated from Steinberg's VST 3 SDK, which Steinberg publishes under the MIT
  licence since version 3.8. "VST" is a trademark
  of Steinberg; read their
  [usage guidelines](https://steinbergmedia.github.io/vst3_dev_portal/pages/VST+3+Licensing/Index.html)
  before you use the name or logo in your marketing.

This is a summary, not legal advice.
