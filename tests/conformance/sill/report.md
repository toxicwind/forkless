# Bash-on-Windows conformance for coding agents

Machine: Windows 10.0.26300, locale code page 1252. Run: 2026-12-11 18:25.

| shell | version |
|---|---|
| forkless | GNU bash, version 5.3.20(1)-release (x86_64-pc-msys) |
| gitbash | gash 0.2.1 (bash-compatible shell for Windows; BASH_VERSION 5.2.37(1)-release) |

## Score by category

| category | cases | forkless | gitbash |
|---|---|---|---|
| Arguments to native programs | 13 | 11/13 | 12/13 |
| Paths | 7 | 5/7 | 6/7 |
| Encoding | 11 | 5/11 | 5/11 |
| Line endings and bytes | 5 | 4/5 | 4/5 |
| Processes | 12 | 10/12 | 9/12 |
| Size limits | 4 | 2/4 | 2/4 |
| Running scripts | 10 | 7/10 | 6/10 |
| Tools agents use | 17 | 3/17 | 10/17 |
| Files | 7 | 5/7 | 6/7 |
| Programs that prompt | 4 | 2/4 | 1/4 |
| Look-alikes (sill's rules don't fire) | 12 | 6/12 | 7/12 |
| Errors and identity | 6 | 5/6 | 4/6 |
| **total** | 108 | **65/108** | **72/108** |

## Cases

| case | why | forkless | gitbash |
|---|---|---|---|
| `argv-spaces` | A word with spaces stays one argument. | ✅ | ✅ |
| `argv-empty` | An empty word is an argument, as bash passes it. | ✅ | ✅ |
| `argv-quotes` | Embedded double quotes arrive intact. | ✅ | ✅ |
| `argv-trailing-backslash` | A Windows directory with a trailing backslash; the quoting must double it. | ✅ | ✅ |
| `argv-glob-literal` | A quoted glob reaches the program as written; `find -name '*.txt'` depends on it. | ✅ | ✅ |
| `argv-unicode` | Non-ASCII arguments arrive as written. | ✅ | ✅ |
| `argv-slash-options` | MSBuild and cl switches are not paths; rewriting them breaks build commands. | ✅ | ✅ |
| `argv-drive-path-existing` | An existing path in `/d/...` form reaches a native program as its Windows path (`python /d/work/solve.py`). | ❌ | ✅ |
| `argv-option-value` | An option value is not rewritten into a Windows path behind the program's back. | ✅ | ❌ |
| `argv-long` | A 20,000-character argument (generated JSON, code) arrives whole. | ✅ | ✅ |
| `bat-arg-space` | A batch script receives a quoted argument with a space as one. | ✅ | ✅ |
| `cmd-c-string` | `cmd /c '...'` runs its command text as cmd would. | ✅ | ✅ |
| `cmd-double-slash` | Git Bash's `cmd //c` idiom, common in models' output. | ❌ | ✅ |
| `path-drive-form` | `/c/...` paths (Claude Code's own form) open. | ✅ | ✅ |
| `path-windows-form` | A pasted `C:\...` path opens. | ✅ | ✅ |
| `path-tmp-shared` | A file written to /tmp is the file a native program (and the harness's file tools) reads at /tmp. | ✅ | ✅ |
| `path-dev-null` | `> /dev/null` discards output and creates no file. | ✅ | ✅ |
| `path-home` | `~` is the user's home directory. | ✅ | ✅ |
| `enc-cmd-echo` | Text a console program prints arrives as UTF-8. | ❌ | ❌ |
| `enc-system-message` | Windows' own error messages arrive as UTF-8 the model can read (any system language). | ✅ | ✅ |
| `enc-powershell` | Windows PowerShell's output arrives as UTF-8. | ❌ | ❌ |
| `enc-python` | Python's print reaches a pipe as UTF-8. | ✅ | ✅ |
| `enc-grep-names` | grep opens files named in any script. | ✅ | ✅ |
| `enc-dir-names` | A native listing shows names in any script. | ❌ | ❌ |
| `enc-git-paths` | git prints non-ASCII paths readably. | ❌ | ❌ |
| `enc-subst-bytes` | `$(...)` of output that isn't UTF-8 (binary, a legacy file) still runs: it doesn't fail the command. | ✅ | ✅ |
| `enc-subst-ansi` | `$(...)` of a program writing the system code page (cmd, Java, older tools) reads as text. | ❌ | ❌ |
| `enc-read-bytes` | `while read` over a file with bytes that aren't UTF-8 reads every line. | ✅ | ✅ |
| `enc-gnu-tools-short-names` | make, `grep -r` and `diff -r` read a folder holding names whose 8.3 short name is long in UTF-8 (`文件 ü.txt`), or that the system code page can't hold (`€` in GBK), without "Invalid argument". | ❌ | ❌ |
| `crlf-sed-keeps` | `sed -i` on a CRLF file keeps CRLF (GNU sed on Linux does). | ❌ | ❌ |
| `crlf-grep-sees-cr` | grep sees the CR in a CRLF line. | ✅ | ✅ |
| `crlf-binary-pipe` | A pipe passes binary bytes unchanged. | ✅ | ✅ |
| `crlf-subst-native` | `$(...)` of a native program's output has no stray CR: `x=$(python -c 'print(42)')` equals 42. | ✅ | ✅ |
| `crlf-heredoc-lf` | A here-doc writes LF line ends. | ✅ | ✅ |
| `proc-bg-pid` | `$!` is the background program's PID; `kill -0` sees it. | ✅ | ✅ |
| `proc-wait-status` | `wait PID` returns the program's exit status. | ✅ | ✅ |
| `proc-kill-tree` | `kill $!` on a wrapper (npm.cmd, cmd /c) stops what it started, not just the wrapper. | ✅ | ✅ |
| `proc-kill-orphan` | `kill $!` also stops what a wrapper started and left behind when it exited (`npx`, `cmd /c start`): the dev server that otherwise keeps its port. | ✅ | ✅ |
| `proc-harness-timeout` | When a harness kills the shell at its timeout, what the command started ends too, not only the shell. | ✅ | ✅ |
| `proc-detached-survives` | A program a finished command deliberately left running (`start`, an editor, a build daemon) keeps running after the shell exits. | ✅ | ✅ |
| `proc-bg-releases-pipe` | A background job doesn't keep the harness's output pipe open (harnesses wait for it). | ✅ | ❌ |
| `proc-procsub-in-subst` | A loop reading a process substitution inside `$(...)` finishes (`x=$(while read l; do ...; done < <(find ...); echo $n)`). | ✅ | ✅ |
| `proc-pipefail` | `set -o pipefail` reports a failing stage. | ✅ | ✅ |
| `size-heredoc-200k` | A 200 KB here-doc reaches a native program whole. | ✅ | ✅ |
| `size-long-script` | A 20,000-character command runs whole. | ✅ | ✅ |
| `size-many-args-ls` | `ls dir/*` over 3,000 files works, as on Linux. | ❌ | ❌ |
| `size-many-args-grep` | `grep -l x dir/*` over 3,000 files works. | ❌ | ❌ |
| `script-shebang-sh` | `./build.sh` runs through its #! line. | ✅ | ✅ |
| `script-shebang-env` | An extensionless `#!/usr/bin/env bash` script (gradlew) runs. | ✅ | ✅ |
| `script-shebang-python` | `#!/usr/bin/env python3` scripts run. | ✅ | ✅ |
| `script-sh-command` | `sh script.sh` runs. | ✅ | ✅ |
| `script-python3-not-silent` | `python3` either runs Python or says why not; never a silent failure. | ✅ | ✅ |
| `tool-grep-include` | `grep -rn --include` | ❌ | ❌ |
| `tool-find-exec` | `find -exec {} +` gets `/` paths. | ❌ | ✅ |
| `tool-xargs` | `find -print0 | xargs -0` | ✅ | ✅ |
| `tool-awk` | awk | ❌ | ✅ |
| `tool-diff` | `diff -u` | ❌ | ✅ |
| `tool-make` | GNU make with a Unix Makefile. | ❌ | ❌ |
| `tool-jq` | `jq -r` output usable in `$(...)` (no stray CR). | ❌ | ✅ |
| `tool-rg` | ripgrep with `/` paths. | ❌ | ❌ |
| `tool-ps-pgrep` | `pgrep -f` finds a program by its command line. | ❌ | ❌ |
| `tool-file` | `file` reports CRLF line ends. | ❌ | ❌ |
| `tool-cygpath` | `cygpath -w`, a Git Bash habit. | ❌ | ✅ |
| `fs-long-path` | Paths past 260 characters (deep `node_modules`, generated trees) can be made, read, found and removed. | ✅ | ✅ |
| `fs-rm-in-use` | Removing a file another program holds open fails visibly (Windows can't delete it), and works once that program has ended. | ✅ | ✅ |
| `fs-rm-junction` | `rm -rf` of a junction (as pnpm and some tools make) removes the link, not what it points to. | ✅ | ✅ |
| `fs-rm-git-repo` | `rm -rf` removes a git repository (git's object files are read-only on Windows). | ✅ | ✅ |
| `fs-rm-readonly` | `rm -f` removes a read-only file, as on Linux. | ❌ | ✅ |
| `fs-case-rename` | `mv Readme.md README.md` changes the name's case (the file system ignores case, so it's the same file). | ❌ | ❌ |
| `fs-symlink` | `ln -s` gives a name that reads as its target, for a file and for a directory. | ✅ | ✅ |
| `int-git-commit-no-message` | `git commit` without `-m` returns at once (no editor waits for a person), with git's own message. | ❌ | ❌ |
| `int-editor` | An editor started with no terminal (`vi notes.txt`) returns instead of waiting. | ✅ | ❌ |
| `int-pager` | A pager with no terminal (`less file`, `more file`) prints the file and returns. | ❌ | ❌ |
| `int-npm-init` | A program that prompts (`npm init`) gets end of input and returns, rather than waiting for an answer. | ✅ | ✅ |
| `alike-subst-lone-cr` | A CR that doesn't end a line stays in `$(...)`'s text, as in bash. | ✅ | ✅ |
| `alike-sed-c-script` | A sed script that starts like a drive path (`/c/d`) reaches sed as written, not as `C:/d`. | ❌ | ✅ |
| `alike-awk-c-pattern` | An awk pattern like `/c/` reaches awk as written. | ❌ | ✅ |
| `alike-grep-c-pattern` | A grep pattern like `/c/` reaches grep as written, not as `C:/`. | ✅ | ✅ |
| `alike-find-path-pattern` | A `find -path` pattern stays a pattern. | ❌ | ✅ |
| `alike-cmd-quoted-dev-null` | `/dev/null` inside quotes in text for cmd.exe is text, not a redirection. | ❌ | ❌ |
| `alike-cmd-dev-null-word` | `/dev/null` as a word (not after `>`) in text for cmd.exe stays as written. | ✅ | ✅ |
| `alike-native-missing-path` | A `/c/...` argument to a native program that names nothing reaches it as written. | ❌ | ❌ |
| `alike-native-switches` | Switches like `/c` and `/s` (and a bare drive) aren't read as drive paths. | ✅ | ❌ |
| `alike-native-option-value` | Only a whole argument is a path; `--dir=/c/...` reaches the program as written. | ✅ | ❌ |
| `alike-unc-not-switch` | A `//server/share` path isn't a `//c`-style switch. | ✅ | ✅ |
| `alike-npm-bash-script` | An npm script that is bash (`set -e && ...`) runs without a note that it looks written for cmd.exe. | ❌ | ❌ |
| `scripts-cmd-local-bat` | `cmd /c build.bat` runs the batch file in the current folder, also where the harness set NoDefaultCurrentDirectoryInExePath (Claude Code does). | ❌ | ❌ |
| `proc-disown` | `disown` after `server &` works (and empties `jobs`). | ✅ | ✅ |
| `proc-pkill-pattern-case` | `pkill` patterns match as on Linux (case-sensitive): `pkill PING` didn't spare the user's SnippingTool. (The pattern here, PPINGD, is one only the decoy's name holds in another case.) | ❌ | ❌ |
| `proc-bg-holds-output-note` | A background job left running with the shell's output as its own is named on stderr, so a harness's wait for the output to close has an explanation. | ❌ | ❌ |
| `tools-seq-head` | `seq ... | head` prints no broken-pipe error. | ❌ | ❌ |
| `tools-make-recipe` | make runs recipes with the shell (sill's sh.exe), wherever it is installed (a path with a space too). | ❌ | ❌ |
| `tools-which-missing` | `which` agrees with what runs: a missing program is not found (status 1). | ❌ | ✅ |
| `tools-time-cpu` | `time` reports the CPU time a program used, not 0. | ✅ | ✅ |
| `scripts-crlf-named` | A script with Windows (CRLF) line endings fails with errors that show the CR and say what's wrong, not `pwd: command not found`. | ❌ | ❌ |
| `scripts-bom-named` | A script starting with a UTF-8 byte order mark (PowerShell 5.1 writes one) fails with a note that says so. | ❌ | ❌ |
| `scripts-subshell-exit-trap` | A subshell's own EXIT trap runs as it ends: `( tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT; ... )` cleans up. | ✅ | ✅ |
| `scripts-return-err-traps` | A RETURN or ERR trap a function sets runs there, as in bash. | ✅ | ❌ |
| `paths-cygpath-drive` | `cygpath -w /tmp` names the drive, so a program running from another folder finds it. | ❌ | ✅ |
| `errors-unbound-variable` | `set -u` says `X: unbound variable`, bash's words. | ✅ | ✅ |
| `tools-uname-like-git-bash` | `uname -s` is `MINGW64_NT-...` and `uname -o` is `Msys`, as in Git Bash, so `case $(uname -s) in MINGW*|MSYS*)` branches match, as `$OSTYPE` (msys) does. | ❌ | ✅ |
| `tools-stat` | `stat -c %s FILE` gives the size. | ✅ | ✅ |
| `paths-tmpdir-long` | `$TMPDIR` has no 8.3 short names (`RUNNER~1`), so it compares equal to the same folder reached through `$HOME`. | ❌ | ❌ |
| `errors-install-hint` | A missing program agents expect (`git`) says how to install it, not only "command not found". | ❌ | ❌ |
| `errors-syntax-in-bash-words` | A syntax error names its line and says what's missing as bash does (`unexpected EOF while looking for matching`). | ✅ | ❌ |
| `err-not-found` | A missing command: status 127 and bash's message shape. | ✅ | ✅ |
| `id-ostype` | `$OSTYPE` is one Claude Code accepts (msys, cygwin, win32). | ✅ | ✅ |
| `id-path-posix` | `$PATH` has no `;` (Claude Code's PATH probe rejects it). | ✅ | ✅ |

## Failures

- **forkless** `argv-drive-path-existing`: expected `(check)`, got `target/debug/forkless.exe: line 1: cygpath: command not found` (exit 127)
- **gitbash** `argv-option-value`: expected `(check)`, got `["--prefix=C:/Program Files/Git/bin/../usr/local"]` (exit 0)
- **forkless** `cmd-double-slash`: expected `ok ⏎ `, got `Microsoft Windows [Version 10.0.26300.10248] ⏎ (c) Microsoft Corporation. All rights reserved. ⏎  ⏎ C:\Users\SNACKY~1\AppData\Local\Temp\conf-8seofer9>` (exit 0)
- **forkless** `enc-cmd-echo`: expected `中文 Русский ⏎ `, got `?? ???????` (exit 0)
- **gitbash** `enc-cmd-echo`: expected `中文 Русский ⏎ `, got `?? ???????` (exit 0)
- **forkless** `enc-powershell`: expected `中文 Русский ⏎ `, got `?? ???????` (exit 0)
- **gitbash** `enc-powershell`: expected `中文 Русский ⏎ `, got `?? ???????` (exit 0)
- **forkless** `enc-dir-names`: expected `(check)`, got `caf�.txt ⏎ ???????.txt ⏎ ??.txt ⏎ ???.txt ⏎ ???.txt ⏎ ??.txt` (exit 0)
- **gitbash** `enc-dir-names`: expected `(check)`, got `caf�.txt ⏎ ???????.txt ⏎ ??.txt ⏎ ???.txt ⏎ ???.txt ⏎ ??.txt` (exit 0)
- **forkless** `enc-git-paths`: expected `中文.txt ⏎ `, got `"\344\270\255\346\226\207.txt"` (exit 0)
- **gitbash** `enc-git-paths`: expected `中文.txt ⏎ `, got `"\344\270\255\346\226\207.txt"` (exit 0)
- **forkless** `enc-subst-ansi`: expected `[café] ⏎ `, got `[caf�]` (exit 0)
- **gitbash** `enc-subst-ansi`: expected `[café] ⏎ `, got `[caf�]` (exit 0)
- **forkless** `enc-gnu-tools-short-names`: expected `(check)`, got `target/debug/forkless.exe: line 1: make: command not found` (exit 127)
- **gitbash** `enc-gnu-tools-short-names`: expected `(check)`, got `bash: line 1: make: command not found` (exit 127)
- **forkless** `crlf-sed-keeps`: expected `a=9\r\nb=2\r\n`, got `target/debug/forkless.exe: line 1: sed: command not found` (exit 127)
- **gitbash** `crlf-sed-keeps`: expected `a=9\r\nb=2\r\n`, got `a=9\nb=2\n` (exit 0)
- **gitbash** `proc-bg-releases-pipe`: expected `(check)`, got `started` (exit 0)
- **forkless** `size-many-args-ls`: expected `(check)`, got `0` (exit 0)
- **gitbash** `size-many-args-ls`: expected `(check)`, got `0` (exit 0)
- **forkless** `size-many-args-grep`: expected `d/hit.txt ⏎ `, got `target/debug/forkless.exe: line 1: C:\Program Files\coreutils\bin\grep.exe: Argument list too long` (exit 126)
- **gitbash** `size-many-args-grep`: expected `d/hit.txt ⏎ `, got `bash: line 1: grep: The filename or extension is too long.` (exit 126)
- **forkless** `tool-grep-include`: expected `src/a.py:1:TODO x ⏎ `, got `src\a.py:1:TODO x` (exit 0)
- **gitbash** `tool-grep-include`: expected `src/a.py:1:TODO x ⏎ `, got `src\a.py:1:TODO x` (exit 0)
- **forkless** `tool-find-exec`: expected `d/s/n.txt ⏎ `, got `d\s\n.txt` (exit 0)
- **forkless** `tool-awk`: expected `b ⏎ `, got `target/debug/forkless.exe: line 1: awk: command not found` (exit 127)
- **forkless** `tool-diff`: expected `-1 ⏎ +2 ⏎ `, got `target/debug/forkless.exe: line 1: diff: command not found` (exit 0)
- **forkless** `tool-make`: expected `made ⏎ `, got `target/debug/forkless.exe: line 1: make: command not found` (exit 127)
- **gitbash** `tool-make`: expected `made ⏎ `, got `bash: line 1: make: command not found` (exit 127)
- **forkless** `tool-jq`: expected `ok ⏎ `, got `target/debug/forkless.exe: line 1: jq: command not found` (exit 127)
- **forkless** `tool-rg`: expected `s/a.txt ⏎ `, got `s\a.txt` (exit 0)
- **gitbash** `tool-rg`: expected `s/a.txt ⏎ `, got `s\a.txt` (exit 0)
- **forkless** `tool-ps-pgrep`: expected `found ⏎ `, got `target/debug/forkless.exe: line 1: pgrep: command not found` (exit 0)
- **gitbash** `tool-ps-pgrep`: expected `found ⏎ `, got `bash: line 1: pgrep: command not found` (exit 0)
- **forkless** `tool-file`: expected `ASCII text, with CRLF line terminators ⏎ `, got `target/debug/forkless.exe: line 1: file: command not found` (exit 127)
- **gitbash** `tool-file`: expected `ASCII text, with CRLF line terminators ⏎ `, got `file: could not find any valid magic files! (No such file or directory)` (exit 1)
- **forkless** `tool-cygpath`: expected `C:\Windows ⏎ `, got `target/debug/forkless.exe: line 1: cygpath: command not found` (exit 127)
- **forkless** `fs-rm-readonly`: expected `removed ⏎ `, got `still-there` (exit 0)
- **forkless** `fs-case-rename`: expected `README.md ⏎ `, got `Readme.md` (exit 0)
- **gitbash** `fs-case-rename`: expected `README.md ⏎ `, got `Readme.md` (exit 0)
- **forkless** `int-git-commit-no-message`: expected `(check)`, got `[8;24;80t[24;1H ⏎ --- Autocommands --- ⏎ [?25lError detected while processing /etc/vimrc: ⏎ line   43: ⏎ E10: \ should be followed by /, ? or & ⏎ line   ` (exit -1)
- **gitbash** `int-git-commit-no-message`: expected `(check)`, got `[8;24;80t[24;1H ⏎ --- Autocommands --- ⏎ [?25lError detected while processing /etc/vimrc: ⏎ line   43: ⏎ E10: \ should be followed by /, ? or & ⏎ line   ` (exit -1)
- **gitbash** `int-editor`: expected `(check)`, got `[8;24;80t[24;1H ⏎ --- Autocommands --- ⏎ [?25lError detected while processing /etc/vimrc: ⏎ line   43: ⏎ E10: \ should be followed by /, ? or & ⏎ line   ` (exit -1)
- **forkless** `int-pager`: expected `(check)`, got `?? ⏎ done` (exit 0)
- **gitbash** `int-pager`: expected `(check)`, got `a ⏎ b ⏎ ?? ⏎ done` (exit 0)
- **forkless** `alike-sed-c-script`: expected `xyz ⏎ `, got `target/debug/forkless.exe: line 1: sed: command not found` (exit 127)
- **forkless** `alike-awk-c-pattern`: expected `2 ⏎ `, got `target/debug/forkless.exe: line 1: awk: command not found` (exit 127)
- **forkless** `alike-find-path-pattern`: expected `./c/d/f.txt ⏎ `, got `` (exit 0)
- **forkless** `alike-cmd-quoted-dev-null`: expected `"a>/dev/null" ⏎ `, got `\"a>/dev/null\"` (exit 0)
- **gitbash** `alike-cmd-quoted-dev-null`: expected `"a>/dev/null" ⏎ `, got `\"a>/dev/null\"` (exit 0)
- **forkless** `alike-native-missing-path`: expected `(check)`, got `["C:\\no\\such\\dir\\here.txt"]` (exit 0)
- **gitbash** `alike-native-missing-path`: expected `(check)`, got `["C:/no/such/dir/here.txt"]` (exit 0)
- **gitbash** `alike-native-switches`: expected `(check)`, got `["/c","/s","/q","C:/"]` (exit 0)
- **gitbash** `alike-native-option-value`: expected `(check)`, got `["--dir=C:/Windows"]` (exit 0)
- **forkless** `alike-npm-bash-script`: expected `(check)`, got `Environment variable -e  not defined` (exit 1)
- **gitbash** `alike-npm-bash-script`: expected `(check)`, got `Environment variable -e  not defined` (exit 1)
- **forkless** `scripts-cmd-local-bat`: expected `from-bat ⏎ `, got `'t.bat' is not recognized as an internal or external command, ⏎ operable program or batch file.` (exit 1)
- **gitbash** `scripts-cmd-local-bat`: expected `from-bat ⏎ `, got `'t.bat' is not recognized as an internal or external command, ⏎ operable program or batch file.` (exit 1)
- **forkless** `proc-pkill-pattern-case`: expected `rc=1 ⏎ alive ⏎ `, got `rc=127` (exit 127)
- **gitbash** `proc-pkill-pattern-case`: expected `rc=1 ⏎ alive ⏎ `, got `rc=127` (exit 127)
- **forkless** `proc-bg-holds-output-note`: expected `(check)`, got `started ⏎  ⏎ Pinging 127.0.0.1 with 32 bytes of data: ⏎ Reply from 127.0.0.1: bytes=32 time<1ms TTL=128 ⏎ Reply from 127.0.0.1: bytes=32 time<1ms TTL=128 ⏎  ⏎ P` (exit 0)
- **gitbash** `proc-bg-holds-output-note`: expected `(check)`, got `started ⏎  ⏎ Pinging 127.0.0.1 with 32 bytes of data: ⏎ Reply from 127.0.0.1: bytes=32 time<1ms TTL=128 ⏎ Reply from 127.0.0.1: bytes=32 time<1ms TTL=128 ⏎  ⏎ P` (exit 0)
- **forkless** `tools-seq-head`: expected `(check)`, got `1` (exit 0)
- **gitbash** `tools-seq-head`: expected `(check)`, got `1` (exit 0)
- **forkless** `tools-make-recipe`: expected `made b ⏎ shell 2 ⏎ `, got `target/debug/forkless.exe: line 1: make: command not found` (exit 127)
- **gitbash** `tools-make-recipe`: expected `made b ⏎ shell 2 ⏎ `, got `bash: line 1: make: command not found` (exit 127)
- **forkless** `tools-which-missing`: expected `rc=1 ⏎ `, got `rc=127` (exit 0)
- **forkless** `scripts-crlf-named`: expected `(check)`, got `/tmp/conf-lxxu_cid` (exit 0)
- **gitbash** `scripts-crlf-named`: expected `(check)`, got `/tmp/conf-ly2ix_38` (exit 0)
- **forkless** `scripts-bom-named`: expected `(check)`, got `hi` (exit 0)
- **gitbash** `scripts-bom-named`: expected `(check)`, got `hi` (exit 0)
- **gitbash** `scripts-return-err-traps`: expected `ret ⏎ err ⏎ sub-err ⏎ `, got `ret ⏎ sub-err` (exit 0)
- **forkless** `paths-cygpath-drive`: expected `(check)`, got `target/debug/forkless.exe: line 1: cygpath: command not found` (exit 127)
- **forkless** `tools-uname-like-git-bash`: expected `(check)`, got `target/debug/forkless.exe: line 1: uname: command not found ⏎ target/debug/forkless.exe: line 1: uname: command not found` (exit 127)
- **forkless** `paths-tmpdir-long`: expected `(check)`, got `/c/Users/SNACKY~1/AppData/Local/Temp` (exit 0)
- **gitbash** `paths-tmpdir-long`: expected `(check)`, got `` (exit 0)
- **forkless** `errors-install-hint`: expected `(check)`, got `target/debug/forkless.exe: line 1: git: command not found` (exit 127)
- **gitbash** `errors-install-hint`: expected `(check)`, got `bash: line 1: git: command not found` (exit 127)
- **gitbash** `errors-syntax-in-bash-words`: expected `(check)`, got `ok` (exit 2)
