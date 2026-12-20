## Decision review

The change makes one lasting decision: where the selected track states the other field order than
the one measured, the report names flashes in that order as not checked rather than measuring the
fields twice.
[ADR 0428](../../../../docs/adr/0428-the-report-names-the-other-field-order-a-container-states-as-not-checked.md)
records it, with the option of measuring both orders and why it lost. It narrows
[ADR 0368](../../../../docs/adr/0368-the-field-model-reads-the-clock-of-mxf-mp4-and-mov-files.md),
which still decides that the fields are measured in the decoder's order.
