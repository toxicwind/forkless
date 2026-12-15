import os, sys
p = os.path.expanduser("~/pens/strawberrychips/product/yongwang/src/probe/ffprobe-cap.test.ts")
s = open(p).read()
def rep(old, new, n=1):
    global s
    c = s.count(old)
    assert c == n, f"count {c} != {n} for {old!r}"
    s = s.replace(old, new)
rep("\tacquireFfprobeSlot,\n", "\tacquirePriorityFfprobeSlot,\n\tacquireFfprobeSlot,\n")
rep("\t\tfor (let i = 0; i < CAP; i++) held.push(await acquireFfprobeSlot());\n\t\texpect(held.every(Boolean)).toBe(true);",
    "\t\tfor (let i = 0; i < CAP - 1; i++) held.push(await acquireFfprobeSlot()); // 5 normal (two-lane partition)\n\t\texpect(await acquirePriorityFfprobeSlot()).toBe(true); // +1 reserved priority = 6 total\n\t\texpect(held.every(Boolean)).toBe(true);")
rep("\t\tfor (let i = 0; i < CAP; i++) releaseFfprobeSlot();\n",
    "\t\treleaseFfprobeSlot(\"priority\");\n\t\tfor (let i = 0; i < CAP - 1; i++) releaseFfprobeSlot();\n")
open(p, "w").write(s)
print("OK edits applied to", p)
