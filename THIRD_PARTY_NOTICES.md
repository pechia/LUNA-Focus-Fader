# Third-Party Notices & Attributions

This document provides attributions and license notices for open-source projects
whose architecture or components are referenced or used by **LUNA Focus Fader**.

---

## Architectural Design References

### 1. Session Ownership, Focus Tracking & Atomic Config Persistence Architecture
- Source project: `ilsd7/UnfocusMute` (https://github.com/ilsd7/UnfocusMute)
- License: Apache License, Version 2.0
- Notice: LUNA Focus Fader is an independent implementation in Tauri + Rust +
  React with percentage-based volume ducking, smooth fading, mixer UI, and
  device-volume monitoring. In accordance with Apache-2.0 Section 4 and defensive
  attribution practices, the full Apache-2.0 license text is included below
  because layered separation, session-ownership tracking, crash-recovery marker
  persistence, intermediate-foreground observation, and atomic config storage
  patterns were studied from the above project's design. All source code in this
  repository was newly written for LUNA Focus Fader with substantial
  modifications and extensions.

### 2. Audio Tool Visual Direction Reference
- Reference project: `flohoeller/affectui` (https://github.com/flohoeller/affectui)
- License: MIT License
- Notice: Referenced for visual aesthetics only (audio mixer channel-strip feel
  and motion polish). No Pro or external affectui package code is bundled; all UI
  components in `focus-fader/src/` are custom-built lightweight React + CSS
  components.

---

## Runtime & Build Dependencies

### Permissive Licenses (MIT / Apache-2.0 / BSD-3-Clause / Zlib / Unicode-3.0)
- **Tauri** (`tauri`, `tauri-runtime`, `tauri-runtime-wry`, `tauri-plugin-global-shortcut`, `@tauri-apps/api`, `@tauri-apps/plugin-global-shortcut`) — Apache-2.0 OR MIT
- **tao / wry / tray-icon / muda / global-hotkey** (Tauri windowing, WebView2 & tray stack) — Apache-2.0 OR MIT
- **windows / windows-core / webview2-com** (Microsoft Windows & WebView2 bindings) — MIT OR Apache-2.0
- **serde / serde_json / url / image / png / flate2 / tokio / parking_lot** — MIT OR Apache-2.0 (with `png`/`flate2` dual-licensed MIT/Apache-2.0, `simd-adler32`/`miniz_oxide` MIT/Zlib/Apache-2.0)
- **ICU4X / Unicode data crates** (`icu_*`, `litemap`, `tinystr`, `writeable`, `yoke`, `zerofrom`, `zerovec`, etc.) — Unicode-3.0
- **BSD-3-Clause crates** (`fdeflate`, `subtle`, `windows-sys` / `dunce` / `open` transitive components) — BSD-3-Clause / MIT / Apache-2.0
- **React / ReactDOM / scheduler** — MIT
- **Vite** (build-time bundler) — MIT
- **NSIS** (installer packager) — zlib/libpng

### Weak-Copyleft Dependencies (MPL-2.0 — Unmodified, File-Level Copyleft)
The following unmodified Rust crates are transitively linked via Tauri's build/runtime stack under the **Mozilla Public License 2.0 (MPL-2.0)**. Because these crates are used without modification, LUNA Focus Fader's own source code remains under the MIT License. Source code for each crate is publicly available on crates.io:

- `cssparser` (0.38.0) — MPL-2.0 — https://crates.io/crates/cssparser
- `cssparser-macros` (0.7.1, proc-macro) — MPL-2.0 — https://crates.io/crates/cssparser-macros
- `dtoa-short` (0.3.5) — MPL-2.0 — https://crates.io/crates/dtoa-short
- `option-ext` (0.2.0) — MPL-2.0 — https://crates.io/crates/option-ext
- `selectors` (0.41.0) — MPL-2.0 — https://crates.io/crates/selectors

Full MPL-2.0 license text: https://www.mozilla.org/en-US/MPL/2.0/

### Runtime Environment Note (Microsoft Edge WebView2)
- LUNA Focus Fader uses the system-provided **Microsoft Edge WebView2 Evergreen Runtime** (pre-installed on Windows 11; downloaded via Microsoft's official Evergreen Bootstrapper by the NSIS installer if missing). No Fixed Version WebView2 runtime binaries are bundled inside LUNA Focus Fader.

---

## Apache License, Version 2.0 (Full Text)

                                 Apache License
                           Version 2.0, January 2004
                        http://www.apache.org/licenses/

   TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION

   1. Definitions.

      "License" shall mean the terms and conditions for use, reproduction,
      and distribution as defined by Sections 1 through 9 of this document.

      "Licensor" shall mean the copyright owner or entity authorized by
      the copyright owner that is granting the License.

      "Legal Entity" shall mean the union of the acting entity and all
      other entities that control, are controlled by, or are under common
      control with that entity. For the purposes of this definition,
      "control" means (i) the power, direct or indirect, to cause the
      direction or management of such entity, whether by contract or
      otherwise, or (ii) ownership of fifty percent (50%) or more of the
      outstanding shares, or (iii) beneficial ownership of such entity.

      "You" (or "Your") shall mean an individual or Legal Entity
      exercising permissions granted by this License.

      "Source" form shall mean the preferred form for making modifications,
      including but not limited to software source code, documentation
      source, and configuration files.

      "Object" form shall mean any form resulting from mechanical
      transformation or translation of a Source form, including but
      not limited to compiled object code, generated documentation,
      and conversions to other media types.

      "Work" shall mean the work of authorship, whether in Source or
      Object form, made available under the License, as indicated by a
      copyright notice that is included in or attached to the work
      (an example is provided in the Appendix below).

      "Derivative Works" shall mean any work, whether in Source or Object
      form, that is based upon (or derived from) the Work and for which the
      editorial revisions, annotations, elaborations, or other modifications
      represent, as a whole, an original work of authorship. For the purposes
      of this License, Derivative Works shall not include works that remain
      separable from, or merely link (or bind) to the Work and Derivative
      Works thereof.

      "Contribution" shall mean any work of authorship, including
      the original version of the Work and any modifications or additions
      to that Work or Derivative Works thereof, that is intentionally
      submitted to Licensor for inclusion in the Work by the copyright owner
      or by an individual or Legal Entity authorized by the copyright owner.

      "Contributor" shall mean Licensor and any individual or Legal Entity
      on behalf of whom a Contribution has been received by Licensor and
      subsequently incorporated into the Work.

   2. Grant of Copyright License. Subject to the terms and conditions of
      this License, each Contributor hereby grants to You a perpetual,
      worldwide, non-exclusive, no-charge, royalty-free, irrevocable
      copyright license to reproduce, prepare Derivative Works of,
      publicly display, publicly perform, sublicense, and distribute the
      Work and such Derivative Works in Source or Object form.

   3. Grant of Patent License. Subject to the terms and conditions of
      this License, each Contributor hereby grants to You a perpetual,
      worldwide, non-exclusive, no-charge, royalty-free, irrevocable
      (except as stated in this section) patent license to make, have made,
      use, offer to sell, sell, import, and otherwise transfer the Work,
      where such license applies only to those patent claims licensable
      by such Contributor that are necessarily infringed by their
      Contribution(s) alone or by combination of their Contribution(s)
      with the Work to which such Contribution(s) was submitted.

   4. Redistribution. You may reproduce and distribute copies of the
      Work or Derivative Works thereof in any medium, with or without
      modifications, and in Source or Object form, provided that You
      meet the following conditions:

      (a) You must give any other recipients of the Work or
          Derivative Works a copy of this License; and

      (b) You must cause any modified files to carry prominent notices
          stating that You changed the files; and

      (c) You must retain, in the Source form of any Derivative Works
          that You distribute, all copyright, patent, trademark, and
          attribution notices from the Source form of the Work,
          excluding those notices that do not pertain to any part of
          the Derivative Works; and

      (d) If the Work includes a "NOTICE" file as part of its
          distribution, then any Derivative Works that You distribute must
          include a readable copy of the attribution notices contained
          within such NOTICE file, excluding those notices that do not
          pertain to any part of the Derivative Works.

   5. Submission of Contributions. Unless You explicitly state otherwise,
      any Contribution intentionally submitted for inclusion in the Work
      by You to Licensor for inclusion in the Work shall be under the
      terms and conditions of this License.

   6. Trademarks. This License does not grant permission to use the trade
      names, trademarks, service marks, or product names of the Licensor,
      except as required for reasonable and customary use in describing the
      origin of the Work and reproducing the content of the NOTICE file.

   7. Disclaimer of Warranty. Unless required by applicable law or
      agreed to in writing, Licensor provides the Work on an "AS IS" BASIS,
      WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or
      implied, including, without limitation, any warranties or conditions
      of TITLE, NON-INFRINGEMENT, MERCHANTABILITY, or FITNESS FOR A
      PARTICULAR PURPOSE.

   8. Limitation of Liability. In no event and under no legal theory,
      shall any Contributor be liable to You for damages, including any
      direct, indirect, direct, special, incidental, or consequential
      damages of any character arising as a result of this License or out
      of the use or distribution of the Work.

   9. Accepting Warranty or Additional Liability. While redistributing
      the Work or Derivative Works thereof, You may choose to offer,
      and charge a fee for, acceptance of support, useful rights, or
      other obligations consistent with this License.
