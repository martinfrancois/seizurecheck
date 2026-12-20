## Approach

After checking the report paths, read the allowance before `input_file` hashes the video.
Pass the result by value to each attempt. A missing reading stays missing. An explicit
limit skips the system query. The command still needs the video dimensions and frame rate
before it compares the estimate with that allowance.

## Trade-off

Another process can claim memory during a long read. The allowance describes the start of
the check. It reserves no memory.
