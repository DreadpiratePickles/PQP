# History rewrite of 2026-11-21

On 2026-11-21 the owner decided to make this repository public. Before publication the commit history was rewritten once, and the result was pushed to a new repository under the same name. The earlier private repository is kept, unchanged, as a private archive.

## What changed

1. Author and committer identity. 106 commits had been made on a second build machine under that machine's local account name and hostname, which belong to another person. They now carry the owner's GitHub identity. The commits by the Cursor agent are unchanged.
2. The same account name inside file contents (paths in `vendor/frodo-kem-rs-0.9.2-nostd.diff`, in two files under `spikes/frodo-nostd/evidence/`, in `stages/03_verify/output/phase0_verdict.md`, and in an early revision of one research note) was replaced by `builder`, and the hostname by `build-host`. No other byte of those files changed. None of them is in `protected.sha256`.
3. Two reports and ten research notes that are not about this project (`reports/Frontier science projects to build.md`, `reports/Useful quantum computing projects.md` and their folders under `research_notes/`) were removed from every commit. Nothing in the repository referred to them.
4. `.gitleaksignore` lists findings by commit id. Its four entries were rewritten to the new ids of the same two commits, so the secret scan gives the same result as before: the same four findings, all recorded as not secrets.

Nothing else was changed: the specification, the threat model, the model, the code, the tests and the vectors are byte for byte the same, and `python3.11 scripts/check_protected.py --require-core protected.sha256` passes on the rewritten history.

## Commit ids quoted in the documents

Every commit id changed. The documents written before the rewrite quote the old ids, and those documents were not edited (several are review verdicts and decision records). The table maps each old id that a document quotes to its new id.

| Old id (quoted in documents) | New id |
|---|---|
| `000dcf2` | `8cf204e` |
| `25c973a` | `dbc9004` |
| `272f7c3` | `6a695d5` |
| `374ed3c` | `eb65d66` |
| `45c4787` | `9e9d820` |
| `480a739` | `a2c5a95` |
| `4e0d0ec` | `1e31317` |
| `5194bc1` | `79989ed` |
| `57d1bd5` | `258c39a` |
| `59de754` | `9de9687` |
| `60b6f60` | `ab7abc8` |
| `611a48b` | `9f3a316` |
| `61aace5` | `8b1b7b0` |
| `62e6858` | `c99cfe3` |
| `680fbe9` | `c448dd1` |
| `69c80d4` | `5e2bd08` |
| `6deb7c1` | `caef7dd` |
| `71f9e33` | `5deb9b7` |
| `7616c02` | `422452a` |
| `7afb3f9` | `e3c02ff` |
| `7ecef5a` | `64eaab8` |
| `9697c95` | `4ec4d3b` |
| `980b598` | `076c1fa` |
| `98e0fb1` | `e35708f` |
| `a810618` | `af90924` |
| `c611deb` | `a36db52` |
| `cb75e10` | `b9e5c7b` |
| `e057e2f` | `e569000` |
| `e498166` | `08c96d9` |
| `e4b496f` | `a1040e4` |

Pull request numbers also changed. Pull requests 1 to 4 of the original repository were merged before the rewrite and exist here only as merge commits. Original pull requests 5, 6, 8, 9, 10, 11, 12, 13 and 14 were re-opened here as 1 to 9, in that order.

## How it was done

`git filter-repo` 2.47.0 on a fresh mirror clone: a mailmap for the identity, `--replace-text` and `--replace-message` for the account name and hostname, `--invert-paths` for the unrelated files, then two further `--replace-text` passes for the `.gitleaksignore` ids. Checks before the push: no occurrence of the account name or hostname in any blob or message of any commit; `git diff` between the old and new tips showing only the files listed above; `gitleaks detect` clean on `main`, on the CI branch and on the stack tip.
