# Supplemental upstream notices

`upstream.json` supplies notices for locked crates whose crates.io archives omit a standalone
license file. Entries identify the exact package/version and source URL. Most texts are retained
from the upstream commit in the crate's `.cargo_vcs_info.json`.

For `selectors`, `convert_case`, `hexf-parse`, `mac` and `seahash`, no standalone license text
was available at that source revision. Their original published Cargo metadata (including
authors and license declarations) is retained together with the corresponding standard text
from SPDX's pinned license-list-data version. No copyright assignment or invented copyright
notice is asserted. This compilation is attribution material, not a legal compatibility audit.

The build combines these entries with license/notice files from Cargo and frontend packages
in `DEPENDENCY_LICENSES.txt`. New dependencies missing both a packaged notice and an entry
stop the distribution build for review. When updating a crate, review its corresponding notice.
