# Anilang 0.1.0 release artifacts

![Anilang release](https://raw.githubusercontent.com/marrionesa/ANILang/main/assets/branding/anilang-banner-primary.jpg)

The user-facing distribution is a native release artifact, not a Cargo
installation. The first release targets Linux `x86_64` and Windows `x86_64`.
Debian-family Linux additionally receives an APT-ready `.deb` package.

Local build:

```bash
./scripts/build-release-artifacts.sh
./scripts/validate-release-artifacts.sh
```

The output contains:

- `anilang_0.1.0_amd64.deb`;
- `anilang-0.1.0-linux-x86_64.tar.gz`;
- `SHA256SUMS`.

The release workflow also builds a Windows executable and produces
`anilang-0.1.0-windows-x86_64.zip` with its SHA-256 file.

The Debian package installs the executable at `/usr/bin/anilang`. Publishing
the `.deb` to GitHub Releases and adding it to the AnimaOS APT catalog are
manual release-owner actions. No workflow in this repository publishes those
artifacts automatically.
