# Decision review

## Does this change make a lasting decision?

Yes. It settles how a report path is checked before the file is read: by creating the side
file the final write makes and dropping it, not by opening the final report or creating
missing directories, and it settles that no message names the side file.

## Decision records of this change

- Added docs/adr/0413-a-report-path-is-checked-before-the-file-is-read.md: a report path is
  checked by creating its side file before the file to check is read, and the message names
  the report, not the side file.

## Records in force that this change relies on

- docs/adr/0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md
- docs/adr/0336-the-report-is-written-to-a-new-temporary-file-beside-its-destination.md
- docs/adr/0356-a-run-writes-the-html-report-without-being-asked.md
