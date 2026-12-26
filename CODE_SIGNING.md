# Code signing policy

LaunchBoost RS is preparing to apply for free code signing from [SignPath.io](https://signpath.io/) with a certificate provided in the name of [SignPath Foundation](https://signpath.org/). The project is not yet approved or signed by SignPath Foundation. Existing releases are unsigned unless explicitly identified otherwise.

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
