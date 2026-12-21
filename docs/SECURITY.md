# Anilang security status

The current MVP includes the HTTP server and enforces filesystem roots, stream
limits, instruction and heap limits, include policies, explicit network/process
capabilities (disabled by default), allowed exception classes, and passive PHAR
descriptors. These controls are intended for controlled deployments; a complete
untrusted-code sandbox is not claimed.

The runtime does not currently expose network, process-spawning, or unserialize
APIs. Their capabilities remain denied until those APIs have explicit policies.

The HTTP document root canonicalizes every resolved path and rejects traversal,
outside-root symlinks, missing resources and directory listing requests. Static
responses include `X-Content-Type-Options: nosniff`; PHP files are executed only
when they are within the configured root and have a PHP extension.
