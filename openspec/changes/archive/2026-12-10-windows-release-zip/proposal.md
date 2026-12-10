## Why

Windows Package Manager accepts a ZIP containing a portable executable. The Windows release ships a gzip-compressed tar archive. [Issue 533](https://github.com/martinfrancois/seizurecheck/issues/533) tracks the package submission.

## What Changes

Publish an additional Windows x86-64 ZIP from the same build that produces the tar archive. Preserve the executable, all notices, the FFmpeg files and their directory layout. Include the ZIP in the checksums and build attestation.

## Capabilities

### Modified Capabilities

- `release-archive`

## Impact

The change affects `cargo xtask dist` and the release workflow. The winget manifest will use the ZIP after a release publishes it.
