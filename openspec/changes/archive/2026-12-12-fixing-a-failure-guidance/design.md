## Decisions

Keep the anchor of each kind in the HTML view's match on the kind, beside the kind's label, and
let the page's headings be the anchors. The unit test derives each heading's GitHub anchor and
checks that every failure and warning kind links to one of them, so a renamed heading or a new
kind fails the test.

Use one page for failures and warnings. A warning's kind needs the same kind of advice, and the
JSON schema lists both kinds.

Link failures and warnings in the report, not in the summary. ADR 0355 keeps the summary to the
answer and one value per line.

## Verification

`cargo test -p seizurecheck-report` runs the unit test over every kind and the HTML test over the
rendered links. The pinned example HTML report is regenerated with
`SEIZURECHECK_WRITE_EXAMPLE_HTML=1`.
