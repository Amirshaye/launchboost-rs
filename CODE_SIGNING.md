# Code signing policy

LaunchBoost RS does not currently have approval for code signing through [SignPath.io](https://signpath.io/) or [SignPath Foundation](https://signpath.org/). We intend to build verifiable public adoption and consider a future application. Existing releases are unsigned unless explicitly identified otherwise; checksums and a verified Git commit are not Authenticode signatures.

## Ownership and roles

Repository owner and maintainer: [Amirshaye](https://github.com/Amirshaye).

- Author/committer: repository owner.
- Reviewer: repository owner reviews contributions before merging.
- Release/signing approver: repository owner.

All members with signing or repository access must enable multi-factor authentication before participating in signing. Each future signing request must be manually approved by the authorized maintainer.

## Build and distribution

Only binaries built from the project's own public source code using an auditable automated GitHub Actions build will be eligible for signing. Third-party binaries will not be signed under the project's certificate. Releases identify the corresponding commit and build. Windows product/file version metadata must match the Cargo package version. Signed files will not be modified after signing. Record and publish SHA-256 digests of release packages.

## Privacy and security

See the [privacy policy](PRIVACY.md). The utility does not modify antivirus settings, inject code, install drivers, or require administrator privileges. Security reports and suspected false positives may be reported through the repository's [issues](https://github.com/Amirshaye/launchboost-rs/issues); avoid publishing secrets or private data.
