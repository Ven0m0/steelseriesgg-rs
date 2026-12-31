# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
Releases and this changelog are generated automatically from
[Conventional Commits](https://www.conventionalcommits.org/) by release-please.

## [0.3.5](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.3.4...v0.3.5) (2026-12-31)


### Documentation

* OpenGG-style landing page and plain-language guides on the Pages site ([d65876a](https://github.com/Ven0m0/steelseriesgg-rs/commit/d65876a88594980cb35038fdde541739b51f01c1))
* plain-language README and ssgg --help text ([4d472a4](https://github.com/Ven0m0/steelseriesgg-rs/commit/4d472a4af80d56954506b6a7861cb2a347ec4d71))

## [0.3.4](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.3.3...v0.3.4) (2026-12-30)


### Added

* **gui:** show whether the daemon runs in the OLED tab and start it ([cc09f71](https://github.com/Ven0m0/steelseriesgg-rs/commit/cc09f71e2bb40e41b0adad939c4545573c06c683))
* **stats:** read CPU temperature, clock and load from LibreHardwareMonitor on Windows ([44af5c4](https://github.com/Ven0m0/steelseriesgg-rs/commit/44af5c4881bbd7fc1bd982c7315c28d879fa0a27))


### Documentation

* GitHub Pages site, README reduced to overview and install ([506bd0b](https://github.com/Ven0m0/steelseriesgg-rs/commit/506bd0b5ae3d8deec3d271a876986fad588a3d68))

## [0.3.3](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.3.2...v0.3.3) (2026-12-29)


### Added

* **cli:** ssgg stats prints the OLED monitor readings as text or NDJSON (EXPERIMENTAL) ([2f6d8c7](https://github.com/Ven0m0/steelseriesgg-rs/commit/2f6d8c76a21f0ed5644b595a418b4ccf4847f04b))
* **gui:** OLED page with mode and stat tabs, monitor preview, pencil; daemon follows config (EXPERIMENTAL) ([160ee0e](https://github.com/Ven0m0/steelseriesgg-rs/commit/160ee0e919a132c7b1722b400a05d7688a1f9d73))
* **onboard:** slot-edit canary journal with identity write, slot-verify and slot-load (EXPERIMENTAL) ([1f925b2](https://github.com/Ven0m0/steelseriesgg-rs/commit/1f925b203bd8635a9ae5ec4f622f2969908ab6d1))
* **stats:** Windows GPU readings from nvidia-smi or PDH counters, AMD temperature through ADL (EXPERIMENTAL) ([22eed3d](https://github.com/Ven0m0/steelseriesgg-rs/commit/22eed3d45043b97cc0414a504f5c7f879bbd8ad8))


### Fixed

* review findings of round 4 (config torn read, ADL load path and lock, journal range checks, stale notes) ([7632d1d](https://github.com/Ven0m0/steelseriesgg-rs/commit/7632d1da815e7f0dfe7331bd2d1b62829c4e295a))


### Documentation

* **readme:** owner edits ([981079e](https://github.com/Ven0m0/steelseriesgg-rs/commit/981079e8d06a12ab0937e8ab2e8929a81edd17dc))
* **readme:** ssgg stats, Windows GPU readings, OLED page and live daemon follow ([6c1c83e](https://github.com/Ven0m0/steelseriesgg-rs/commit/6c1c83ec74375ad01f08c7d374289c3df5fede79))

## [0.3.2](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.3.1...v0.3.2) (2026-12-28)


### Added

* **keyboards:** wire legacy Apex siblings 0x1204 0x1206 0x1208 0x120A as EXPERIMENTAL ([fa97543](https://github.com/Ven0m0/steelseriesgg-rs/commit/fa97543baad4d0d4f474b63a75e21fed467672c3))
* **pollrate:** add --rebind and a modprobe.d file for --persistent on Linux (EXPERIMENTAL) ([bf4bd97](https://github.com/Ven0m0/steelseriesgg-rs/commit/bf4bd97956b82bc0726ff173d3e72b5865e64e92))
* **remap:** wait for the keyboard to come back after an unplug instead of exiting (EXPERIMENTAL) ([481b6c8](https://github.com/Ven0m0/steelseriesgg-rs/commit/481b6c8dd3531f919963cb3dc3402f55442e1b65))


### Fixed

* **gui:** clear the Write status on cancel and show the backup folder in the written line ([3e095ea](https://github.com/Ven0m0/steelseriesgg-rs/commit/3e095eabf70fa9c85755ad6d938d5340d97c93a7))
* **keyboards:** udev rules and softer claims for the legacy Apex siblings, refresh generated products ([eeb2d41](https://github.com/Ven0m0/steelseriesgg-rs/commit/eeb2d41324b5d952d2b3c51d39e30ee8173d4623))


### Changed

* bump the cargo-all group with 2 updates ([f51f5b8](https://github.com/Ven0m0/steelseriesgg-rs/commit/f51f5b89e29154f55d68a32963099ace21b48e1a))
* update dependency rust to v1.101.0 ([7805ec1](https://github.com/Ven0m0/steelseriesgg-rs/commit/7805ec17f911b06b0678297fd59865fbbf68b896))


### Documentation

* **plan:** record the 2026-12-28 software sweep and the closed issues ([3732f08](https://github.com/Ven0m0/steelseriesgg-rs/commit/3732f080c2cdd6d4511f5a1ce1b0b11ae82ed1c3))

## [0.3.1](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.3.0...v0.3.1) (2026-12-21)


### Fixed

* **rgb:** no underflow for a gradient on a board with no zones ([1c7ec56](https://github.com/Ven0m0/steelseriesgg-rs/commit/1c7ec56ca9fb513fb78c6a553c8704268607855d))

## [0.3.0](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.2.12...v0.3.0) (2026-12-20)


### ⚠ BREAKING CHANGES

* **release:** the release assets ssgg-linux-x86_64, ssgg-gui-linux-x86_64, ssgg-linux-x86_64-v3 and ssgg-gui-linux-x86_64-v3 are no longer published. Use the .pkg.tar.zst, the deb or the AppImage instead; each installs ssgg and ssgg-gui.

### Added

* **apex:** add [EXPERIMENTAL] legacy Apex (0x1202) 5-zone keyboard driver ([c75b4a5](https://github.com/Ven0m0/steelseriesgg-rs/commit/c75b4a53edd6b7afed4cd60d1f8e12bed9967e97))
* **apex:** use single-packet 00 07 00 all-zones frame and add ssgg rgb zones CLI ([a5151ba](https://github.com/Ven0m0/steelseriesgg-rs/commit/a5151ba6e893bb8eb7e175c45032943cba0f3120))
* **daemon:** retry devices that failed to open at start ([a16d24b](https://github.com/Ven0m0/steelseriesgg-rs/commit/a16d24b369c32657d913b5d9da977ddbbcad3be0))
* **oled:** picture and GIF mode in the editor, the daemon and ssgg oled play ([4c58d4b](https://github.com/Ven0m0/steelseriesgg-rs/commit/4c58d4b3feb8e852f74c485eec1fc5a21c86e896))
* **oled:** system monitor pages with GG icons, GPU readings and [oled] config ([a43dd37](https://github.com/Ven0m0/steelseriesgg-rs/commit/a43dd377e1dffc08061420d0f083dc3e473d98ad))
* **release:** drop the plain Linux binaries from releases ([f116539](https://github.com/Ven0m0/steelseriesgg-rs/commit/f116539dc02604c01e63af02bb672138823e9d2c))
* **release:** MSI, deb and AppImage installers of ssgg-gui with the ssgg CLI ([9a1e911](https://github.com/Ven0m0/steelseriesgg-rs/commit/9a1e9118aad919d5eba797b0cc36903d5899fac0))


### Fixed

* **apex:** 0x1202 brightness waits for a colour, rgb zones refuses a sixth colour ([4ba7bc8](https://github.com/Ven0m0/steelseriesgg-rs/commit/4ba7bc83d011945e21805a11764721d254952abe))
* **apex:** preserve saved static/zone colors and brightness across CLI calls ([f4509c7](https://github.com/Ven0m0/steelseriesgg-rs/commit/f4509c70a88050ae648532caec0615afc9c5ad5a))
* **daemon:** clear saved zone colours when the effect changes ([fed1689](https://github.com/Ven0m0/steelseriesgg-rs/commit/fed16893e432850891fd81c3198f4973eb556728))
* **oled,daemon:** review findings on the OLED tab and the device retry ([1567f0b](https://github.com/Ven0m0/steelseriesgg-rs/commit/1567f0bf76d064e6475651dd0177b570e9b7ea04))
* **release:** review findings on the installers, dev-tools and the docs ([dc97675](https://github.com/Ven0m0/steelseriesgg-rs/commit/dc9767523744c203d05675da855e18b0b304c4d9))


### Changed

* update dependency ubuntu to v26 ([51044fa](https://github.com/Ven0m0/steelseriesgg-rs/commit/51044faeca97a353aed6fa2e80bd3419f46a413b))


### Documentation

* **apex:** mark the 0x1202 00 07 00 five-zone frame confirmed (Linux, 2026-12-14) ([e1c7fbc](https://github.com/Ven0m0/steelseriesgg-rs/commit/e1c7fbc7a535bcd7a7dd49a502ddef9e5ba27880))

## [0.2.12](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.2.11...v0.2.12) (2026-12-13)


### Added

* **gui:** block a Rapid Tap Write on a half pair, a repeated key, Key Guard, a second point or a macro ([a37e398](https://github.com/Ven0m0/steelseriesgg-rs/commit/a37e3980c49647cbe7126850e9cea7c71cb8a1c1))
* **gui:** Rapid Tap tab and Key Guard captions in the Gen3 keyboard editor (GG modes 0-3 from a static read, EXPERIMENTAL) ([0a8bf71](https://github.com/Ven0m0/steelseriesgg-rs/commit/0a8bf71c854c362b05e6b2a8f256873423eb569e))


### Fixed

* **actuation:** refuse a rapid-trigger sensitivity outside 1-40 tenths of a mm (felt on 0x1628, 2026-12-13) ([1e8d7f6](https://github.com/Ven0m0/steelseriesgg-rs/commit/1e8d7f651ad6c0478303b4223f9c7f52dbfe5b6f))


### Documentation

* **gg:** Rapid Tap modes, Protection Mode and Rapid Trigger encodings seen in a GG-written slot ([24d7c06](https://github.com/Ven0m0/steelseriesgg-rs/commit/24d7c06a9081074020a4cb710b3a5a3c6c42b468))
* P9 hardware results (Rapid Trigger unit, slot 4 write replay) and open items ([fe71a7b](https://github.com/Ven0m0/steelseriesgg-rs/commit/fe71a7b584370a892b44159064a9b3cc599784d9))

## [0.2.11](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.2.10...v0.2.11) (2026-12-13)


### Added

* **apex-pro-tkl-2024:** live actuation on 0x1642 with its own hall table ([#383](https://github.com/Ven0m0/steelseriesgg-rs/issues/383)) ([89cfe29](https://github.com/Ven0m0/steelseriesgg-rs/commit/89cfe29ff72f412fc17b55c7fc20f4c91b76e276))
* **gamesense:** per-key context colours, bitmaps and persistent bindings ([#384](https://github.com/Ven0m0/steelseriesgg-rs/issues/384)) ([407621d](https://github.com/Ven0m0/steelseriesgg-rs/commit/407621de74a8a1f4c704ff78789739c81d38bc64))
* **gui:** OpenGG-style shell, merged Keyboard page, Settings page ([15a2481](https://github.com/Ven0m0/steelseriesgg-rs/commit/15a248154a5048d4cef9d169001077315dc51c53))


### Fixed

* **apex-pro-tkl-2024:** light the ISO keys #' and &lt;&gt;| in the direct frame ([#382](https://github.com/Ven0m0/steelseriesgg-rs/issues/382)) ([7dfeced](https://github.com/Ven0m0/steelseriesgg-rs/commit/7dfecedf0343d578b9407e08652473f1756bb6ae))
* **gamesense:** open the temp file for write before sync_all so saving works on Windows ([ebe653b](https://github.com/Ven0m0/steelseriesgg-rs/commit/ebe653bf56866207f16315e0b767ece1c944c931))
* **gui:** retry stray chunk replies, name keyboard functions, read FF FF second point as off ([9fb62e4](https://github.com/Ven0m0/steelseriesgg-rs/commit/9fb62e47f92576cf23b07e858ec35ea8572ebe8f))
* **gui:** review fixes - popup focus, plain About URL, re-read after write, autostart path guard ([696961d](https://github.com/Ven0m0/steelseriesgg-rs/commit/696961dbe62f5b95589df6ffb7a03e9c7048a57e))

## [0.2.10](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.2.9...v0.2.10) (2026-12-12)


### Added

* OpenGG round 2 - gg_capture script, OLED system monitor, Tauri shell for ssgg-gui ([#380](https://github.com/Ven0m0/steelseriesgg-rs/issues/380)) ([0324f15](https://github.com/Ven0m0/steelseriesgg-rs/commit/0324f15f0f30e9497b01c325aef8086d08590beb))

## [0.2.9](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.2.8...v0.2.9) (2026-12-10)


### Fixed

* **gui:** drop user-derived parts from temp paths and allocation sizes (CodeQL [#16](https://github.com/Ven0m0/steelseriesgg-rs/issues/16), [#18](https://github.com/Ven0m0/steelseriesgg-rs/issues/18), [#19](https://github.com/Ven0m0/steelseriesgg-rs/issues/19)) ([200afa7](https://github.com/Ven0m0/steelseriesgg-rs/commit/200afa7b4901be048513ce0248cfa4bd539faf7d))


### Documentation

* **capture:** GG frames for effect, brightness, per-key, second actuation, idle timeout on 0x1628 ([7ea829a](https://github.com/Ven0m0/steelseriesgg-rs/commit/7ea829a6b767195c3f0d7336ab0a896fb59700e1))

## [0.2.8](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.2.7...v0.2.8) (2026-12-10)


### Added

* **gui:** Keyboard tab for on-board profile slots, GG-style multi-key actuation [EXPERIMENTAL] ([f640c65](https://github.com/Ven0m0/steelseriesgg-rs/commit/f640c654f646f08d1c698027701f87949b660ce9))
* **gui:** Lighting tab with in-process effects, per-key frames that persist, GG-style editor layout ([4aac617](https://github.com/Ven0m0/steelseriesgg-rs/commit/4aac617070c0d1d5b2556b03ad86ad86c71a9dc8))

## [0.2.7](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.2.6...v0.2.7) (2026-12-08)


### Added

* **keyboards:** Apex 3 zones as 10 vertical columns [EXPERIMENTAL] ([24cb7d1](https://github.com/Ven0m0/steelseriesgg-rs/commit/24cb7d1788bc16c9e079376c74292744206fb171))

## [0.2.6](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.2.5...v0.2.6) (2026-12-07)


### Fixed

* **apex-pro:** ISO keys, per-key merge base and daemon frame rate on 0x1610 ([4b4c9a9](https://github.com/Ven0m0/steelseriesgg-rs/commit/4b4c9a9513137af0929fecad5f5ffc9381797eaa)), closes [#372](https://github.com/Ven0m0/steelseriesgg-rs/issues/372)

## [0.2.5](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.2.4...v0.2.5) (2026-12-06)


### Added

* **gui:** Mouse tab in ssgg-gui ([#371](https://github.com/Ven0m0/steelseriesgg-rs/issues/371)) ([28d2b6a](https://github.com/Ven0m0/steelseriesgg-rs/commit/28d2b6a8b2476860f66fd15a316cf854763c369e))

## [0.2.4](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.2.3...v0.2.4) (2026-12-06)


### Added

* **mouse:** ssgg mouse dpi --preset sets one Rival 600 DPI preset ([#369](https://github.com/Ven0m0/steelseriesgg-rs/issues/369)) ([18d91a7](https://github.com/Ven0m0/steelseriesgg-rs/commit/18d91a7a9adc9a1a06dc54a7552be6d516802977))
* **mouse:** ssgg mouse save writes the Rival 600 settings to on-board memory ([#367](https://github.com/Ven0m0/steelseriesgg-rs/issues/367)) ([ef5e4df](https://github.com/Ven0m0/steelseriesgg-rs/commit/ef5e4dfa6c7ecfdbd1135580777aa5ca0af7fb11))

## [0.2.3](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.2.2...v0.2.3) (2026-12-04)


### Added

* **mouse:** Rival 600 DPI, polling rate and LED colour ([#362](https://github.com/Ven0m0/steelseriesgg-rs/issues/362)) ([2442c46](https://github.com/Ven0m0/steelseriesgg-rs/commit/2442c467972d07f09ec36cc488e4819a988dee6f))


### Fixed

* **gui:** draw the editor API token from the OS random number generator ([#363](https://github.com/Ven0m0/steelseriesgg-rs/issues/363)) ([f698b4d](https://github.com/Ven0m0/steelseriesgg-rs/commit/f698b4d40ca34ae6b2f302a49019de7096671bde))

## [0.2.2](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.2.1...v0.2.2) (2026-12-04)


### Fixed

* **rgb:** use CSS values for named colours and persist state on exit ([38350f5](https://github.com/Ven0m0/steelseriesgg-rs/commit/38350f5ac558c5a962157e64b8f4e56331f36592))

## [0.2.1](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.2.0...v0.2.1) (2026-12-03)


### Fixed

* **keyboards:** per-key and firmware probe on the Apex Pro TKL (0x1614), hardware results ([#359](https://github.com/Ven0m0/steelseriesgg-rs/issues/359)) ([41c4424](https://github.com/Ven0m0/steelseriesgg-rs/commit/41c442409c4352c4460b249789f7bf0db9bec377))


### Changed

* bump cookie from 0.18.2 to 0.18.3 ([#357](https://github.com/Ven0m0/steelseriesgg-rs/issues/357)) ([b40b4d1](https://github.com/Ven0m0/steelseriesgg-rs/commit/b40b4d1ce278d474a52d38a7f00ce8f3f67646f8))
* bump the cargo-all group with 3 updates ([#360](https://github.com/Ven0m0/steelseriesgg-rs/issues/360)) ([83420ff](https://github.com/Ven0m0/steelseriesgg-rs/commit/83420ff43eacc60468dac812d0b19baa788563e6))
* update rust crate windows-sys to 0.101 ([44e9f93](https://github.com/Ven0m0/steelseriesgg-rs/commit/44e9f93d1652c62eddba2389f22e7bffd5f5b389))

## [0.2.0](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.1.24...v0.2.0) (2026-11-28)


### ⚠ BREAKING CHANGES

* **devices:** the library renames pub capability fields and methods to can_* and adds new can_* and behaviour fields (ModelCaps, KeyboardModel, Nova7Model, HeadsetCapabilities, MouseSpec, DpiSpec, DeviceCapabilities, Keyboard::supports_* -> can_*), so code that builds these structs must change; it also removes the unused Apex3Tkl::PRODUCT_ID, Apex7::PRODUCT_ID and ApexProTkl2023::PRODUCT_ID constants. The ssgg-gui headset JSON keys change from auto_off/chat_mix/status to can_set_auto_off/can_report_chat_mix/can_report_status, the editor's generated product table key onboard becomes can_use_onboard_profile, and `ssgg validate --output` writes can_* capability keys (old reports still read).

### Changed

* **devices:** model capabilities as can_* flags ([6833296](https://github.com/Ven0m0/steelseriesgg-rs/commit/68332965806618d6a437f7f4cc8ae290d61a54df))
* update dependency rust to v1.100.1 ([2aae1e5](https://github.com/Ven0m0/steelseriesgg-rs/commit/2aae1e5add293bfec91d8332f7f09f05d6899f06))
* update pre-commit hook python-jsonschema/check-jsonschema to v0.40.0 ([ebefa8a](https://github.com/Ven0m0/steelseriesgg-rs/commit/ebefa8a7d3271df523e7c3f7a3c46e662baf003e))


### Documentation

* **readme:** point Arch users to the in-repo PKGBUILD ([7d23377](https://github.com/Ven0m0/steelseriesgg-rs/commit/7d233777dfb8f7c640bce982dd8a9cf855ed5b17))

## [0.1.24](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.1.23...v0.1.24) (2026-11-26)


### Added

* **mouse:** Rival 3 Gen 2 DPI stages, per-zone colour and hardware results ([#345](https://github.com/Ven0m0/steelseriesgg-rs/issues/345)) ([9c5c61e](https://github.com/Ven0m0/steelseriesgg-rs/commit/9c5c61e13746f1f90da90eb0432988990fab13cb))


### Fixed

* **headsets:** no ChatMix on the Arctis Nova 5 (0x2232) ([#347](https://github.com/Ven0m0/steelseriesgg-rs/issues/347)) ([f2452fb](https://github.com/Ven0m0/steelseriesgg-rs/commit/f2452fb5480f78d6918fa623f12f57e0fcd7156d))
* **nova-pro:** decode connection and charging from the b7 state byte ([4748655](https://github.com/Ven0m0/steelseriesgg-rs/commit/4748655bf549841896579f23b43f51bb3ee594e5))
* **udev:** stop granting /dev/uinput and the input group by default ([#346](https://github.com/Ven0m0/steelseriesgg-rs/issues/346)) ([0271954](https://github.com/Ven0m0/steelseriesgg-rs/commit/0271954f465b715dc5197c08a611f20f370e4fb2))


### Changed

* bump the cargo-all group with 4 updates ([#349](https://github.com/Ven0m0/steelseriesgg-rs/issues/349)) ([b8e72cb](https://github.com/Ven0m0/steelseriesgg-rs/commit/b8e72cbc03d93d1eb2fbdc50d5472ef2480cb4a7))
* update all dependencies ([4b56575](https://github.com/Ven0m0/steelseriesgg-rs/commit/4b5657580a73452ac59e52b66b4a4ec7d658f3d4))

## [0.1.23](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.1.22...v0.1.23) (2026-11-19)


### Fixed

* **keyboards:** route the Apex 5 (2024) 0x1650 to the Gen 1 0x3A direct frame ([#339](https://github.com/Ven0m0/steelseriesgg-rs/issues/339)) ([d031416](https://github.com/Ven0m0/steelseriesgg-rs/commit/d03141692acaef85133bdc0512c4e7e6aa23be71))


### Changed

* bump sysinfo from 0.40.1 to 0.40.3 in the cargo-all group ([#341](https://github.com/Ven0m0/steelseriesgg-rs/issues/341)) ([1175995](https://github.com/Ven0m0/steelseriesgg-rs/commit/1175995071bb316269d219984d761478804975d4))

## [0.1.22](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.1.21...v0.1.22) (2026-11-15)


### Fixed

* **ci:** install rustup in the Arch release container so the build tracks stable rustc ([abd1922](https://github.com/Ven0m0/steelseriesgg-rs/commit/abd192259e4e5cb63021f0aa6f595b21e749f788))


### Documentation

* **protocol:** Gen 1 0x60 meta_toggle_hid static analysis ([#336](https://github.com/Ven0m0/steelseriesgg-rs/issues/336)) ([facf5a0](https://github.com/Ven0m0/steelseriesgg-rs/commit/facf5a00a3f6f86dab1d582944415beb02416399))

## [0.1.21](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.1.20...v0.1.21) (2026-11-14)


### Fixed

* **actuation:** limit live rapid-tap pairs to 5 to match the profile editor ([a97d299](https://github.com/Ven0m0/steelseriesgg-rs/commit/a97d299ce1f6cb7f3971683019ee259116ee8a16))
* **audio:** build the audio feature on non-Linux targets without libpulse ([5e53fe1](https://github.com/Ven0m0/steelseriesgg-rs/commit/5e53fe163cd4a70e618866a2f211feb0297efb20))


### Changed

* update dependency rust to v1.100.0 ([0a688f3](https://github.com/Ven0m0/steelseriesgg-rs/commit/0a688f3117357834f26b1a0fb7f42120926e772f))


### Documentation

* **firmware:** Ghidra pass over GG firmware and engine, correct first-pass notes ([cbea218](https://github.com/Ven0m0/steelseriesgg-rs/commit/cbea2180212a7aa912d8b5b28acdd432df97d864))

## [0.1.20](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.1.19...v0.1.20) (2026-11-11)


### Added

* **apex-2023:** confirm Gen3 on-board profile read on 0x1628 (fw 1.1… ([#333](https://github.com/Ven0m0/steelseriesgg-rs/issues/333)) ([d8007c7](https://github.com/Ven0m0/steelseriesgg-rs/commit/d8007c714b102d3fdbf3c08aedace49b84379b66))

## [0.1.19](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.1.18...v0.1.19) (2026-11-10)


### Changed

* update build.rs minifiers to v0.158.0 ([#330](https://github.com/Ven0m0/steelseriesgg-rs/issues/330)) ([46aa0cb](https://github.com/Ven0m0/steelseriesgg-rs/commit/46aa0cb69009296db9d3603dce77cfbf482aa5e0))

## [0.1.18](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.1.17...v0.1.18) (2026-11-09)


### Changed

* bump toml from 1.1.8+spec-1.1.0 to 1.2.0+spec-1.1.0 in the cargo-all group ([#328](https://github.com/Ven0m0/steelseriesgg-rs/issues/328)) ([026622f](https://github.com/Ven0m0/steelseriesgg-rs/commit/026622ffff6f6446917c093742f4995dcebef9e2))

## [0.1.17](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.1.16...v0.1.17) (2026-11-04)


### Fixed

* **deps:** pin oxc to 0.95 to match minify-html and fix release build ([7ae1c46](https://github.com/Ven0m0/steelseriesgg-rs/commit/7ae1c4654767123e4980f1ace71292d8afae500f))

## [0.1.16](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.1.15...v0.1.16) (2026-11-04)


### Changed

* update all dependencies to 0.157 ([#320](https://github.com/Ven0m0/steelseriesgg-rs/issues/320)) ([ac30b66](https://github.com/Ven0m0/steelseriesgg-rs/commit/ac30b6647b2f0a7c6636277b5821117306aa4d9a))

## [0.1.15](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.1.14...v0.1.15) (2026-11-02)


### Added

* **keyboards:** enable per-key RGB on the Apex Pro (2024) 0x1640 ([#318](https://github.com/Ven0m0/steelseriesgg-rs/issues/318)) ([fb1748f](https://github.com/Ven0m0/steelseriesgg-rs/commit/fb1748fc6704a420fb7bb6529a1b547d2d6aedde))


### Fixed

* **keyboards:** build the 0x1640 key map with the Apex Pro map and drop its unaddressable Menu key ([88bc309](https://github.com/Ven0m0/steelseriesgg-rs/commit/88bc3098176918320338527228d57466aa178b24))


### Documentation

* **plan:** mark Apex Pro 2024 0x1640 hardware test done ([#318](https://github.com/Ven0m0/steelseriesgg-rs/issues/318)) ([2d0f183](https://github.com/Ven0m0/steelseriesgg-rs/commit/2d0f18308a493b98f4cd488dd363963902075b8d))

## [0.1.14](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.1.13...v0.1.14) (2026-11-01)


### Added

* **headset:** import fork headset work (Nova 7 Gen 2 confirmed, persistent settings, GUI tab) ([#316](https://github.com/Ven0m0/steelseriesgg-rs/issues/316)) ([8208f6d](https://github.com/Ven0m0/steelseriesgg-rs/commit/8208f6df0a3c045b39791917caf47383bab8482b))


### Fixed

* **renovate:** automerge maintenance updates without approval ([9c44d1b](https://github.com/Ven0m0/steelseriesgg-rs/commit/9c44d1b5d25b36d5b19ab97491a7a47e7e3f3064))


### Changed

* update rust crate sysinfo to 0.40.0 ([7267fb3](https://github.com/Ven0m0/steelseriesgg-rs/commit/7267fb3e9e5f954503f06e3f32faaf3fb1ca15a8))

## [0.1.13](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.1.12...v0.1.13) (2026-10-26)


### Changed

* **apex-2023:** keep last-sent colour and threshold frames in one SentFrames store ([c570060](https://github.com/Ven0m0/steelseriesgg-rs/commit/c5700605308b89b06c8e60f8844d4f615dc631e6))

## [0.1.12](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.1.11...v0.1.12) (2026-10-25)


### Fixed

* **apex-pro-tkl-2023:** use GG's 40-step actuation table ([#311](https://github.com/Ven0m0/steelseriesgg-rs/issues/311)) ([f070eea](https://github.com/Ven0m0/steelseriesgg-rs/commit/f070eea1e1e57d994192bc00df3aa97e145f34e1))

## [0.1.11](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.1.10...v0.1.11) (2026-10-25)


### Changed

* update rust crate parking_lot to 0.13.0 ([d38d069](https://github.com/Ven0m0/steelseriesgg-rs/commit/d38d069cc8b0cb5bf3df5fbca74b17f3567b35b1))

## [0.1.10](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.1.9...v0.1.10) (2026-10-21)


### Added

* **apex-2023:** improve desktop app, add generic x86-64 compiling ([#307](https://github.com/Ven0m0/steelseriesgg-rs/issues/307)) ([689322f](https://github.com/Ven0m0/steelseriesgg-rs/commit/689322fdbb7a00739f7a404f31ec8314d5827920))

## [0.1.9](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.1.8...v0.1.9) (2026-10-21)


### Added

* **apex-2023:** keep unlisted keys on per-key frames, correct 1.0mm … ([#305](https://github.com/Ven0m0/steelseriesgg-rs/issues/305)) ([5b3bcfd](https://github.com/Ven0m0/steelseriesgg-rs/commit/5b3bcfd72086262a5bb693d49efd83a938338ecc))

## [0.1.8](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.1.7...v0.1.8) (2026-10-21)


### Added

* **gui:** live lighting panel served by ssgg gui ([#303](https://github.com/Ven0m0/steelseriesgg-rs/issues/303)) ([a23bed4](https://github.com/Ven0m0/steelseriesgg-rs/commit/a23bed40be78223aa3df9c00fcf4e0734c058743))
* onboard profile support for Apex 7 (supersedes [#301](https://github.com/Ven0m0/steelseriesgg-rs/issues/301)) ([#302](https://github.com/Ven0m0/steelseriesgg-rs/issues/302)) ([3d2ae40](https://github.com/Ven0m0/steelseriesgg-rs/commit/3d2ae40b00a717df960bd58656edb031fff50404))

## [0.1.7](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.1.6...v0.1.7) (2026-10-17)


### Changed

* update dependency rust to v1.99.1 ([a5700a0](https://github.com/Ven0m0/steelseriesgg-rs/commit/a5700a0f67cb564a0d53a0205f98e37167b71674))

## [0.1.6](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.1.5...v0.1.6) (2026-10-15)


### Added

* add scripts/capture-device.ps1 USBPcap helper for new-device captures ([dadc47a](https://github.com/Ven0m0/steelseriesgg-rs/commit/dadc47a885e88a0c2ebad597537bffda39eba75c))
* support wired Apex Pro TKL 2023 (0x1628) RGB lighting ([dadc47a](https://github.com/Ven0m0/steelseriesgg-rs/commit/dadc47a885e88a0c2ebad597537bffda39eba75c))

## [0.1.5](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.1.4...v0.1.5) (2026-08-26)


### Fixed

* **keyboards:** make RGB work on Apex Pro TKL Gen 3 (2024) ([#290](https://github.com/Ven0m0/steelseriesgg-rs/issues/290)) ([360b6c6](https://github.com/Ven0m0/steelseriesgg-rs/commit/360b6c6d7fc7fb6c9636a44ead65c08a1c67cccd))

## [0.1.4](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.1.3...v0.1.4) (2026-08-18)


### Fixed

* **build:** disable global sccache wrapper, unavailable in CI ([6d51f38](https://github.com/Ven0m0/steelseriesgg-rs/commit/6d51f38aa00aa85fd1dbfb5b7efad2a7cf443b73))

## [0.1.3](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.1.2...v0.1.3) (2026-08-18)


### Fixed

* **ci:** create tag and release on manual dispatch when tag is missing ([434a9cd](https://github.com/Ven0m0/steelseriesgg-rs/commit/434a9cd39b640029653e81cc5fcadeb6b54abf44))

## [0.1.2](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.1.1...v0.1.2) (2026-07-03)


### Changed

* fix synchronous file open blocking async diagnostics ([3cc60ef](https://github.com/Ven0m0/steelseriesgg-rs/commit/3cc60ef78c1655689ab28c536a4fcab82663e23a))

## [0.1.1](https://github.com/Ven0m0/steelseriesgg-rs/compare/v0.1.0...v0.1.1) (2026-06-19)


### Added

* **release:** adopt Keep a Changelog and automate releases with release-please ([1e2c81a](https://github.com/Ven0m0/steelseriesgg-rs/commit/1e2c81a2ee7cbd083bd9c4a7bbbbc42e73328aba))
* **release:** keep PKGBUILD pkgver in sync via release-please ([95774b7](https://github.com/Ven0m0/steelseriesgg-rs/commit/95774b71e19d6a776d3708d87770568659746c71))


### Fixed

* **ci:** address PR review on release automation ([efdb349](https://github.com/Ven0m0/steelseriesgg-rs/commit/efdb34983bdfd1aa49bd4fe01390daee3f52c31f))
* **ci:** push release-please tag with a PAT so release.yml triggers ([bdb29a4](https://github.com/Ven0m0/steelseriesgg-rs/commit/bdb29a4caae176cbee478127389a0d83878f880c))
* **deps:** update all dependencies ([aafd6dc](https://github.com/Ven0m0/steelseriesgg-rs/commit/aafd6dc6f143a7ddfb75f4b08906a97e5323dc5e))
* **pkgbuild:** reference $srcdir directly in build functions ([c27c030](https://github.com/Ven0m0/steelseriesgg-rs/commit/c27c030ecd357ff20df1d4eafe31a9e715cf66dd))
* **pkgbuild:** resolve cargo paths at build time, not parse time ([3f4fa96](https://github.com/Ven0m0/steelseriesgg-rs/commit/3f4fa96b2e5e0daa0e6b9ffe9966b41bcef0ff4a))
* remove needless borrow in write_core_props (clippy::needless_borrow) ([df80739](https://github.com/Ven0m0/steelseriesgg-rs/commit/df807390937f1c4141cc1a6a03981fdbad655c82))


### Documentation

* add database-schemas.md (merged engine + prism + sonar schemas) ([9054ce6](https://github.com/Ven0m0/steelseriesgg-rs/commit/9054ce6af104b2aa7d93fdb227882b47c78017bb))
* clarify unverified protocol status and zone mapping for Apex 3 TKL ([07d0139](https://github.com/Ven0m0/steelseriesgg-rs/commit/07d013966ed76f7254de07471f3f425edc49ef0f))
* consolidate database schemas into single reference ([32eb2c2](https://github.com/Ven0m0/steelseriesgg-rs/commit/32eb2c22b192033bddf700178d5b19e993fec7be))
* consolidate development docs from 10 files to 4 ([2d1f3e1](https://github.com/Ven0m0/steelseriesgg-rs/commit/2d1f3e10ebcbc991c68a8e4c1362366b40783fe7))
* escape lone backtick in zone map table cell ([5f33498](https://github.com/Ven0m0/steelseriesgg-rs/commit/5f33498b2b55696b9df8263162a50ed6444fb6f3))
* fix agnix errors and reduce warnings to 1 ([9ddf684](https://github.com/Ven0m0/steelseriesgg-rs/commit/9ddf6849a2f84ae6d863fa421519e1383df78518))
* fix agnix errors and reduce warnings to 1 ([58b8bd9](https://github.com/Ven0m0/steelseriesgg-rs/commit/58b8bd9301ad6d4fdb4f236de148a695e4451388))
* fix corrupted table separator rows in database-schemas.md ([cb17b17](https://github.com/Ven0m0/steelseriesgg-rs/commit/cb17b173beac9e93bf535d5d04ef2a8f758562f9))
* fix trailing pipe in table separators, clarify PID encoding; add git allowlist to project settings ([e309216](https://github.com/Ven0m0/steelseriesgg-rs/commit/e309216e73a7eb1b0a7cdbcc2b4f7a10e54c6165))
* prune stale tasks from TODO/PLAN, refocus on Apex 3 TKL RGB ([83f7704](https://github.com/Ven0m0/steelseriesgg-rs/commit/83f7704f5d4c5cd61e91611fb09f690e8befdadf))
* remove device-pid-registry.md (merged into devices.md) ([017a800](https://github.com/Ven0m0/steelseriesgg-rs/commit/017a80076f9c13d595a8d6b5cde28c55b309af52))
* remove device-registry.md (merged into devices.md) ([625458a](https://github.com/Ven0m0/steelseriesgg-rs/commit/625458af55ec1296ec98b2fcf0f0c7c3ef5c5789))
* remove engine-db-schema.md (merged into database-schemas.md) ([bcc439f](https://github.com/Ven0m0/steelseriesgg-rs/commit/bcc439f2bb28dfdeef1b1feb343ca74fe55b660b))
* remove gg-internal-api.md (GG internals ssgg doesn't use) ([2007f33](https://github.com/Ven0m0/steelseriesgg-rs/commit/2007f33397bdc8315d36d4d38834b05859ca1182))
* remove gg-reflection.txt (raw dump, superseded) ([4d8e2e9](https://github.com/Ven0m0/steelseriesgg-rs/commit/4d8e2e937ce71327a48df86ad17ec00d488836d3))
* remove preflight-findings.md (findings captured in other docs) ([9abd786](https://github.com/Ven0m0/steelseriesgg-rs/commit/9abd7864fe778dfc7391debf97f51f9e0d229adb))
* remove prism-schema.md (merged into database-schemas.md) ([167560a](https://github.com/Ven0m0/steelseriesgg-rs/commit/167560aa2dbb9c41fa2a407c6404be2d85e4fbb3))
* remove sonar-schema.md (merged into database-schemas.md) ([1aeac24](https://github.com/Ven0m0/steelseriesgg-rs/commit/1aeac24fdd09cddd157313c3fbf36c694c36d881))
* reorganize and expand AGENTS.md with structured module layout ([f504d5e](https://github.com/Ven0m0/steelseriesgg-rs/commit/f504d5ed0beb1b8ec9a52815e4f82e6d92c0daa9))
* update AGENTS.md with accurate file map and fix ctxlint errors ([67fb20a](https://github.com/Ven0m0/steelseriesgg-rs/commit/67fb20a834a37379fe132db4a9e74c82b1245e04))

## [0.1.0](https://github.com/Ven0m0/steelseriesgg-rs/releases/tag/v0.1.0) (2026-05-31)

Initial release of the open-source SteelSeries GG replacement for Linux.

### Added

- Type-safe HID report builder for talking to SteelSeries devices instead of
  hand-written byte arrays.
- RGB lighting control: colors, effects, per-key effects, and zone-to-HID
  mapping.
- Apex keyboard protocol implementation and headset protocol support.
- Device discovery with hot-plug detection and device fingerprinting.
- GameSense-compatible HTTP server on port 27301 with a localhost-only CORS
  policy.
- Profile save/load as TOML and `~/.config/ssgg/config.toml` configuration.
- Runtime diagnostics, RGB validation, and performance management.
- Optional `audio` feature: PulseAudio/PipeWire mixer.
- Optional `sonar` feature: SteelSeries Sonar HTTP integration.
- Experimental `experimental-apex-2023` feature for Apex Pro TKL 2023 direct
  per-key RGB (reverse-engineered, unverified on hardware).
- udev rules and a systemd user unit for installation.
