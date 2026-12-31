# Design

## Context

The comparison needs the picture size, which came from the first decoded picture. `avformat_find_stream_info`
decodes pictures even earlier.

## Goals / Non-Goals

At every value of the memory a file gets the result it had, or exit code 3. No figure of the estimates changes.

## Decisions

- A reading of its own gives each video stream a decoder with FFmpeg's option `max_pixels` up to its first picture.
  It can end the run and do nothing else. FFmpeg then reads ahead without a limit.
- The limit is twice the pixels whose estimate fits, at least 4096 by 2048, and four times that for a stream that
  cannot be the video.
- The decoder of the video keeps the limit for the codecs whose size can change and whose errors name it.
- A run whose time range ends right before a picture that is too large ends with exit code 3 too, because the decoder
  can have dropped the last pictures of the range.
- `DecodeError::TooManyPixels` carries the size, and the command words it as the existing refusal.

ADR 0737 has the options and the reasons.

## Risks / Trade-offs

Some files get exit code 3 with little memory where they had a verdict. ADR 0737 lists them.
