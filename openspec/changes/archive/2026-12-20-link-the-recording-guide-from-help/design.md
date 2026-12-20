## Approach

The guide gets a page of its own rather than a section of `docs/reading-the-output.md`, so that
the help can print its URL without an anchor. A URL with an anchor would pass the help's width of
100 columns for a release tag. The URL is built like the link to reading the output, from the
same Git reference.

## Risks

The help test checks the URL and the line above it. A renamed page breaks the test, and the
anchor check of the docs catches links to it.
