## ADDED Requirements

### Requirement: The Windows program is available as a portable ZIP

`cargo xtask dist` for Windows x86-64 MUST write both the existing `.tar.gz` and a `.zip` with the same base name. The ZIP MUST contain the same files at the same paths, with identical file contents. Given the same tar archive, rebuilding the ZIP MUST reproduce its bytes. The release MUST publish the ZIP with its SHA-256, SHA3-256 and build attestation.

#### Scenario: A Windows release is built

- **WHEN** a release builds `x86_64-pc-windows-msvc`
- **THEN** the ZIP contains `seizurecheck.exe` under the same versioned directory as the tar archive
- **AND** every notice, licence, FFmpeg patch and build record in the tar archive is present in the ZIP
- **AND** the published checksums and build attestation cover the ZIP

#### Scenario: A Linux or macOS release is built

- **WHEN** the release builds a Linux or macOS target
- **THEN** it writes only the tar archive for that target
