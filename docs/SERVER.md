# Anilang Server status

The native HTTP/1.1 server is implemented with Tokio and Hyper. It provides
document-root routing, GET/POST/HEAD handling, superglobals, cookies, sessions,
multipart uploads, request limits, filesystem policies, isolated contexts and a
bounded `WorkerPool`. The `Transport` enum contains placeholders for HTTP/2 and
HTTPS/Rustls, but neither transport is wired to the listener or CLI in 0.1.0.
Only HTTP/1.1 is an active and tested transport.

## Static assets and website routing

The server now distinguishes PHP scripts from static files. It serves HTML,
CSS, JavaScript, JSON, SVG, PNG, JPEG, WebP, ICO and WOFF2 with explicit MIME
types and `X-Content-Type-Options: nosniff`. Directories resolve `index.php`
first and `index.html` second; directory listings are never generated.

GET responses include their real `Content-Length`. HEAD responses omit the body
while retaining the length that the equivalent GET would return. Query strings
are preserved for PHP requests. Canonical document-root resolution rejects
parent traversal, encoded traversal that cannot resolve inside the root, and
symlinks whose canonical target is outside the root.

The first dogfooding application lives in `website/public` and is started with:

```bash
./target/release/anilang serve website/public 127.0.0.1:18080
```
