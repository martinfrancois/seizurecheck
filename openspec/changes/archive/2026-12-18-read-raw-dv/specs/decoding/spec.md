## ADDED Requirements

### Requirement: DV in raw DV, MOV and AVI

The decoder SHALL read DV25 in 4:2:0 from a raw DV file, from MOV and from AVI, and DVCPRO50 in
4:2:2 and DVCPRO HD at 1280 by 1080 in 4:2:2 from MOV and from AVI.

#### Scenario: The DV formats in each container

- **WHEN** a frame of DV25 PAL is decoded from a raw DV, a MOV or an AVI file, or a frame of
  DVCPRO50 or of DVCPRO HD 1080 from a MOV or an AVI file
- **THEN** the file reports its container, the codec `dvvideo`, its pixel format and its size, and
  yields its frame
