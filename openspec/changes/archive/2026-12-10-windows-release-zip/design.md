## Decisions

Convert the completed Windows tar archive to ZIP in the release xtask. Reading the tar entries makes the two archives share the same directory layout, permissions and payload bytes. Use DEFLATE so File Explorer and winget can extract the executable. The release job smoke-tests the program that Windows extracts from the ZIP.

## Verification

Compare every member of both archives in the xtask test. Build a second ZIP from the same input and compare bytes. Check the release workflow on Windows before publication.
