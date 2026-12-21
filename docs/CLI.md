# Anilang CLI

The executable is `anilang`. End users normally need only `--version`, `run`,
`check`, `compile` and `serve`; `test` and `package` are local developer tools.

```text
anilang --version
anilang run script.php
anilang check script.php
anilang compile script.php
anilang test
anilang serve [document-root] [address]
anilang package checksum artifact
anilang package manifest-check manifest
anilang package lock-check anilang.lock
anilang package cache-put artifact
anilang package install-cache checksum destination
anilang package lock-add lockfile package version source checksum
```

`serve` uses HTTP/1.1 and accepts request, instruction and memory-slot limits.
The package commands operate only on local files and the local cache; they do
not contact a registry or publish anything.
