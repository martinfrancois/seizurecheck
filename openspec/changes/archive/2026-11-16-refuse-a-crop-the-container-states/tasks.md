# Tasks

## 1. Tests first

- [x] 1.1 Fixtures from `generate.sh`: a flashing border with and without a Matroska crop over it,
      and a flash in the middle under the same crop in Matroska and MP4
- [x] 1.2 The decoder reports the crop of the three and none for the fourth
- [x] 1.3 The command gives no verdict for the three and a fail for the fourth

## 2. Implementation

- [x] 2.1 `Crop` and `VideoInfo::container_crop`, read from the stream's side data
- [x] 2.2 The refusal in the command

## 3. Records

- [x] 3.1 ADR 0204, a note in ADR 0081, `docs/README.md`, the page of what a pass does not cover
- [x] 3.2 `ci/run`

## Workflow follow-up

The change is archived in the same pull request.
