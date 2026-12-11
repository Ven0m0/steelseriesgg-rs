# Glossary

Domain terms used in code, docs and reviews. Source code wins over this file.

**Keyboard model**: the per-product-ID row in `KEYBOARD_MODELS` (`src/devices/keyboards/models.rs`). It
decides the class discovery builds, the registry name, the raw-hidraw fallback and the direct frame. A
product ID without a row is not a keyboard to discovery.

**Keyboard class**: what a keyboard model is built as (`KeyboardClass`): `ApexProTkl2023` for the
direct-lighting models, `Apex7` for the on-board profile protocol, `Apex3`, `Apex3Tkl`, `ApexM750`, or
`Generic`. The class decides what a keyboard can do beyond lighting.

**Direct frame**: a model's live lighting report (`DirectFrame`): packet id (`0x3A`, `0x40`, or `0x61` /
`0x21` for the wireless boards through the receiver / over the cable), report length and key table. One fixed
frame per model, no init report, no firmware poll. All `[EXPERIMENTAL]` except the hardware results in
`.claude/rules/experimental-protocol.md`.

**Last-sent frame**: the last direct frame (colours, per product ID) or threshold frame (actuation, per
layer, wired `0x1628`) ssgg sent, kept by `SentFrames` in the config directory. These boards have no
read-back, so it is the only base a per-key change can be merged onto. It does not see changes made by GG
or on the board since.
