# ICC profiles for the tests of images and videos

The `.iccp` files hold PNG chunk data. Each starts with the name `sRGB`, a zero
byte and compression method 0. The rest is a zlib stream containing an unmodified
profile from [Compact ICC Profiles at bdd84663](https://github.com/saucecontrol/Compact-ICC-Profiles/tree/bdd84663061bc4ae95ca70decff54f581e27f702/profiles).
The project releases the profiles under [CC0 1.0 Universal](https://github.com/saucecontrol/Compact-ICC-Profiles/blob/bdd84663061bc4ae95ca70decff54f581e27f702/license).

| Original file | Bytes | SHA3-256 of the original file |
| --- | ---: | --- |
| sRGB-v4.icc | 480 | 2bd357e18c4afce5fd847e61041440f908cbe37ce574ce52b03242756a4247c7 |
| DisplayP3-v4.icc | 480 | 92cf43cc5439deef73542bb2e432ac0241766c584dc9ee12da3a11d49d8de6db |
| sRGB-v2-magic.icc | 736 | 077ca9be0c99166e4f65e515b63f3c41db347c8bfe58f572750a9344a8c1db83 |
| sRGB-v2-nano.icc | 410 | ac8f5ff79e522a0da3bfdf9a9f5961e7199eb04b9ab40076c3a8175efc51ac10 |
| scRGB-v2.icc | 372 | ebd87744a9ed830d4ac67d51baac81b2e966bddb47b6adfc9e94df7608bf858b |

The [profile descriptions](https://github.com/saucecontrol/Compact-ICC-Profiles/blob/bdd84663061bc4ae95ca70decff54f581e27f702/readme.md)
identify the v4 curves as parametric. The two sRGB v2 profiles hold the curve in
tables of 182 and 20 values. The red, green and blue curve tags of each profile
hold the same values. The scRGB profile has a linear curve.
The shared name checks that the decoder uses the contents to choose the primaries
and curve. The tests write the still pictures and animations with the PNG encoder.
For WebP and AVIF they put the profile inside the zlib stream into copies of fixtures.

To reproduce the files, put the originals in this directory and run this
command. Only the reproduction step needs Python.

```sh
python3 - <<'PY'
import hashlib
from pathlib import Path
import zlib

for name in ["sRGB-v4", "DisplayP3-v4", "sRGB-v2-magic", "sRGB-v2-nano", "scRGB-v2"]:
    data = Path(name + ".icc").read_bytes()
    print(name, len(data), hashlib.sha3_256(data).hexdigest())
    Path(name + ".iccp").write_bytes(b"sRGB\0\0" + zlib.compress(data, 0))
PY
```
