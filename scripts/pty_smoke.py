#!/usr/bin/env python3
"""Run kestrel in a pseudo-terminal, drive it with keys, and measure its overhead.

Usage: scripts/pty_smoke.py [path-to-binary] [seconds]
"""
import fcntl, os, pty, select, struct, subprocess, sys, termios, time

binary = sys.argv[1] if len(sys.argv) > 1 else "target/release/kestrel"
secs = float(sys.argv[2]) if len(sys.argv) > 2 else 20

master, slave = pty.openpty()
fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 48, 160, 0, 0))
env = dict(os.environ, TERM="xterm-256color")
p = subprocess.Popen([binary], stdin=slave, stdout=slave, stderr=slave, env=env, close_fds=True)
os.close(slave)

total = 0
def pump(t):
    global total
    end = time.time() + t
    while time.time() < end:
        r, _, _ = select.select([master], [], [], 0.05)
        if r:
            try:
                total += len(os.read(master, 65536))
            except OSError:
                return

def cpu_seconds(pid):
    out = subprocess.run(["ps", "-o", "time=", "-p", str(pid)], capture_output=True, text=True).stdout.strip()
    if not out:
        return None
    m, s = out.split(":")
    return int(m) * 60 + float(s)

keys = ["2", "t", "j", "j", "\r", "\t", "\t", "\x1b", "a", "v", "3", "4", "5", "1", "?", "\x1b", "2", "/", "z", "s", "h", "\r", "\x1b"]
pump(3)
c0, t0 = cpu_seconds(p.pid), time.time()
step = secs / (len(keys) + 1)
for k in keys:
    os.write(master, k.encode())
    pump(step)
    if p.poll() is not None:
        print("EXITED EARLY with", p.returncode)
        sys.exit(1)
c1, t1 = cpu_seconds(p.pid), time.time()
children = subprocess.run(["pgrep", "-P", str(p.pid)], capture_output=True, text=True).stdout.split()
os.write(master, b"q")
t_quit = time.time()
# Keep draining the pty while waiting, otherwise the child's final writes block on tty close.
while p.poll() is None and time.time() - t_quit < 5:
    pump(0.01)
if p.poll() is None:
    p.kill()
    print("FAILED: did not exit within 5s of 'q'")
    sys.exit(1)
rc = p.returncode
quit_ms = (time.time() - t_quit) * 1000
time.sleep(0.5)
leftover = [c for c in children if subprocess.run(["ps", "-p", c], capture_output=True).returncode == 0]
print(f"cpu: {(c1 - c0) / (t1 - t0) * 100:.2f}% of one core over {t1 - t0:.1f}s")
print(f"output: {total / 1024:.0f} KiB, exit code {rc}, quit took {quit_ms:.0f} ms, leftover children: {leftover}")
sys.exit(0 if rc == 0 and not leftover else 1)
