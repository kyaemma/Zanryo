# Third-party notices and Zanryo artwork

## Scope

Copyright (C) 2026 kyaemma and Zanryo contributors.

The original code in this version of Zanryo is licensed under **AGPL-3.0-only**: `app/`, `hub/`, `installer/`, the renderer, and original supporting tools and scripts. The complete, unmodified GNU license text is in [LICENSE](LICENSE). Copyright remains with the respective contributors; no copyright assignment is implied.

This grant does not replace the licenses or ownership of third-party code, fonts, names or logos. Keep upstream notices when redistributing those materials. The dependency manifests and lockfiles record the versions used; they do not relicense dependencies as AGPL.

## Fonts

Inter Latin 400/600/700 is redistributed by the renderer from `@fontsource/inter`, under **SIL Open Font License 1.1**. Its full license and copyright notice are preserved in [OFL.txt](hub/renderer/assets/fonts/OFL.txt). See the [asset provenance](hub/renderer/assets/README.md). The renderer build copies the fonts and license to `dist/assets/fonts/`.

## Provider identities

The names and logos of OpenAI/Codex, Anthropic/Claude, Google/Antigravity and xAI/Grok belong to their respective owners. They identify quota providers and do not imply affiliation or endorsement. Zanryo grants no rights over those third-party marks.

The renderer's Claude and Codex symbols are documented in [provider asset provenance](hub/renderer/assets/providers/README.md). The Antigravity and Grok paths in [Desktop provider identities](app/src/lib/providers.ts) come from `@lobehub/icons`, as recorded in that file. The upstream MIT notice is reproduced below. Copyright permission for the icon code does not grant trademark or endorsement rights.

Source of the following notice: [LobeHub Icons LICENSE](https://github.com/lobehub/lobe-icons/blob/master/LICENSE).

MIT License

Copyright (c) 2023 LobeHub

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

## Dependencies and external runtimes

Rust crates, JavaScript packages, Go modules, operating-system libraries and external runtimes retain their upstream licenses. This includes GPUI, Svelte/Tauri, SQLite, the optional Node runtime and the Satori/resvg renderer dependencies. These components are not authored or relicensed by Zanryo. Upstream licenses and any source-availability obligations must be preserved when distributing built artifacts; this document is not a complete binary license bundle.

Provider CLIs prepared by the Hub are downloaded from their upstream origins into the operator's storage. They have their own terms; the Zanryo license does not relicense those CLIs, provider services or account data.

## Original Zanryo artwork and project identity

To the extent the project holds copyright in original Zanryo artwork included in this repository, it permits reuse and adaptation, including commercial use, under the same **AGPL-3.0-only** terms. No separate graphics license is introduced. Third-party elements described above are excluded from that grant.

Forks and derivatives should clearly identify their own origin and modifications. Permission to reuse artwork does not authorize fraudulent claims that a fork is the official Zanryo project or is endorsed by its maintainers. This identity clarification does not reduce any rights granted by the AGPL.
