# Design

## Context

FFmpeg 9.0.2 copies the container's display matrix into every decoded frame and appends the one
of a display orientation message after it, so a frame can carry two. The H.264 decoder gives the
message's turn only to the picture that carries it, while the `ffmpeg` program keeps the last turn
it saw for the pictures after it.

## Goals / Non-Goals

Show the pictures as the `ffmpeg` program shows them where that program shows each frame alike.
Turning frames of one video in different ways, and resolving a conflict between the container and
the stream, are out of scope: those files get no verdict.

## Decisions

Read every display matrix entry of each decoded frame rather than parse the SEI ourselves, so the
reading stays FFmpeg's. The first picture fixes the turn. A picture whose entries disagree, a later
picture that asks for another turn, and a key picture without a turn after pictures that stated
one are refused. A picture between key pictures without a matrix keeps the turn, as the `ffmpeg`
program does. ADR 0432 records the options and their reasons.

## Risks / Trade-offs

An H.264 stream that states its turn only on its first picture and has later key pictures
without the message gets no verdict, although the `ffmpeg` program shows every picture turned:
FFmpeg gives those key pictures no matrix, and players that follow the persistence rule of the
message show them as stored, so the picture as shown is unclear. The HEVC decoder of FFmpeg
keeps the turn on later key pictures, so an HEVC stream like that is turned throughout, as the
`ffmpeg` program shows it. The refusal rests on what FFmpeg gives each picture. The EXIF orientation of a PNG, MJPEG or WebP picture also reaches the
frames as a display matrix and is now applied.
