# Design

Check the center patch for a displacement that reproduces the sparse foreground along two
perpendicular axes. A half step along either axis or across a cell diagonal must put dots in
the gaps. Check the same displacement and both luminances in patches covering the frame.
Use the foreground at quarter-pitch intervals to follow one family of rows. Feed those rows
to the existing scan and motion stages on the original pixel grid.

The ordinary scan handles frames outside this test. The pattern model lists the size, contrast
layout and pitch limits. The synthetic set keeps the original video for the regression.
