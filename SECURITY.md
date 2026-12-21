# Security policy

Anilang is experimental software. Do not use the 0.1.0 MVP for untrusted
production workloads without an independent security review.

Please report suspected vulnerabilities privately to the project maintainer
before opening a public issue. Include the affected component, reproduction
steps, impact and the smallest useful proof of concept. Do not include real
credentials or personal data.

The project currently validates security boundaries through the Rust tests and
the scripts under `website/tests/`; these checks do not constitute a complete
security guarantee.
