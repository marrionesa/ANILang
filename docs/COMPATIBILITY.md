# Compatibility matrix

| Target | Status |
|---|---|
| PHP 8.4 | Primary oracle and implemented subset: tags, variables, literals, arithmetic, arrays, references, functions, control flow, exceptions, basic classes/objects, properties, constructors, methods, include/require, standard-library subset, CLI and HTTP; fixtures pass |

Official PHP CLI is intended only as a differential-test oracle. It is not used
by the Anilang runtime. Versions newer than PHP 8.4 may be used for exploratory
checks, but compatibility is only claimed against the documented PHP 8.4 subset.

Known differences remain in advanced object semantics, language-level resource APIs, complete warning semantics,
multipart sessions/files, PHP extensions and advanced serialization. These are
tracked in the internal engineering roadmap rather than hidden behind the
compatibility matrix.

The native server additionally supports the website-serving subset: PHP/HTML
responses, static HTML/CSS/JavaScript/JSON/SVG/PNG/JPEG/WebP/ICO/WOFF2 assets,
directory indexes, query strings and coherent HEAD lengths. HTTP/2 and TLS/Rustls
are represented only as reserved transport modes; they are not active listener
protocols in 0.1.0.
