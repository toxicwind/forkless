# Security policy

forkless executes arbitrary shell code by design (it is a Bash engine).
Report vulnerabilities privately — do not open public issues for
exploitable flaws.

- **Report:** open a private security advisory on GitHub
  (toxicwind/forkless → Security → Report a vulnerability), or contact
  the maintainers through the repo owner profile.
- **Scope:** memory safety in the Rust engine, privilege bypass in spawn
  paths, argument/path injection into native children, and any way a
  script transcends its ostensible sandbox/namespace boundaries.
- **Out of scope:** the shell running the commands you gave it. If a
  script you chose to run did something, that's the contract working.
- **Response:** acknowledgement within a week; fix coordinated with the
  reporter before disclosure.
