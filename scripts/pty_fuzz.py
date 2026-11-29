#!/usr/bin/env python3
"""Mash random keys, mouse events and resizes at kestrel in a pty; fail if it dies.

Signal-sending keys are excluded so the fuzzer can't kill real processes.
Usage: scripts/pty_fuzz.py [binary] [seconds] [seed]
"""
import fcntl, os, pty, random, select, struct, subprocess, sys, termios, time

binary = sys.argv[1] if len(sys.argv) > 1 else "target/release/kestrel"
secs = float(sys.argv[2]) if len(sys.argv) > 2 else 30
rng = random.Random(int(sys.argv[3]) if len(sys.argv) > 3 else 1)

# No x/X/K/z/N/y/Y/o (signals, renice, clipboard, Finder) and no q.
SAFE = list("1234567890tavVrcmeiwpnuICHLf/?=<>.,[]-+ gGjkhlER") + [
    "\x1b", "\r", "\t", "\x1b[Z", "\x1b[A", "\x1b[B", "\x1b[C", "\x1b[D",
    "\x1b[5~", "\x1b[6~", "\x1b[H", "\x1b[F", "\x7f", "\x1bOP",
]

def mouse(rng):
    b = rng.choice([0, 64, 65])  # left click, wheel up, wheel down
    return f"\x1b[<{b};{rng.randint(1, 200)};{rng.randint(1, 60)}M"

master, slave = pty.openpty()
def resize(w, h):
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", h, w, 0, 0))
resize(140, 40)
p = subprocess.Popen([binary, "--no-config", "-i", "250"], stdin=slave, stdout=slave, stderr=slave, close_fds=True)

def pump(t):
    end = time.time() + t
    while time.time() < end:
        r, _, _ = select.select([master], [], [], 0.01)
        if r:
            try:
                os.read(master, 1 << 16)
            except OSError:
                return

pump(2)
end = time.time() + secs
n = 0
while time.time() < end:
    roll = rng.random()
    if roll < 0.05:
        resize(rng.randint(20, 250), rng.randint(5, 80))
        os.kill(p.pid, 28)  # SIGWINCH
    elif roll < 0.25:
        os.write(master, mouse(rng).encode())
    else:
        k = rng.choice(SAFE)
        # Typing inside the filter or dialogs: send a few chars at once sometimes.
        os.write(master, (k * rng.randint(1, 3)).encode())
    n += 1
    pump(rng.choice([0.0, 0.005, 0.02, 0.1]))
    if p.poll() is not None:
        print(f"FAILED: kestrel exited with {p.returncode} after {n} events")
        sys.exit(1)
# Leave any dialog / filter / inspector, then quit. Pauses keep crossterm
# from reading ESC+key as Alt+key.
for k in [b"\x1b", b"\x1b", b"\x1b", b"q"]:
    os.write(master, k)
    pump(0.3)
t = time.time()
while p.poll() is None and time.time() - t < 5:
    pump(0.02)
if p.poll() is None:
    subprocess.run(["/usr/bin/sample", str(p.pid), "1", "-file", "/tmp/kestrel_hang.txt"], capture_output=True)
    print("FAILED: still running 5s after quit; stack sample in /tmp/kestrel_hang.txt")
    p.kill()
    sys.exit(1)
print(f"ok: {n} events, exit code {p.returncode}")
sys.exit(0 if p.returncode == 0 else 1)
