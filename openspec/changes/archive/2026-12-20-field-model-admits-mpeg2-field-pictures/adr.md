[ADR 0414](../../../../docs/adr/0414-the-field-model-admits-mpeg-2-field-pictures.md) narrows
ADR 0264, ADR 0307 and ADR 0368. The field model admits MPEG-2 frames coded as pairs of field
pictures in timed containers. The first coded field picture gives the order. Both fields must
be centered and pass the chroma check.
