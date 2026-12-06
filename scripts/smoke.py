#!/usr/bin/env python3
"""Smoke test on the VM in UTM:  scripts/smoke.py   (or `make smoke`). Exit 0 = every check passed.

Updates the disk, boots the Nova VM (it is stopped first), leaves the desktop, runs /usr/share/smoke.sh and reads the
report from the VM's serial port (disk/nova-serial). Then checks that Ctrl-C stops a computing program."""
import os, select, subprocess, sys, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import vmclip

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
os.chdir(ROOT)


def tool(*args):
    return subprocess.run([sys.executable, 'scripts/utm.py', *args], capture_output=True)


def typed(serial, text):
    """A line for Nova's console, over the serial line: the virtual keyboard can lose keys (docs/IDEAS.md)."""
    serial.sendall(b'\nNTR? type ' + text.encode() + b'\n')


def leave_desktop():
    for x, y in (('80', '30'), ('144', '688')):          # Nova menu, Exit Nova (the last of 16 items)
        tool('click', x, y)
        time.sleep(1.5)


def received(serial):
    """What arrived on the serial port within a second (b'' if nothing)."""
    return serial.recv(4096) if select.select([serial], [], [], 1)[0] else b''


def trace_dump(serial):
    """Ask the kernel for its system trace over the serial line; the lines go to build/smoke-trace.log. True = complete."""
    serial.sendall(b'\nNTR? dump\n')
    data, deadline = b'', time.time() + 30
    while time.time() < deadline and b'NTR end' not in data:
        data += received(serial)
    os.makedirs('build', exist_ok=True)
    open('build/smoke-trace.log', 'wb').write(data)
    return b'NTR end' in data and b'heartbeat' in data and b'program crash.efi spin' in data


def main():
    tool('stop')
    for cmd in (['./scripts/make-disk.sh'], ['./scripts/run.sh', '--control'], [sys.executable, 'scripts/vmwait.py', '150']):
        r = subprocess.run(cmd, capture_output=True)
        if r.returncode:
            print('smoke: failed at', ' '.join(cmd))
            print((r.stdout + r.stderr).decode('utf-8', 'replace').strip())
            os.makedirs('build', exist_ok=True)
            tool('shot', os.path.join(ROOT, 'build/smoke-stuck.png'))
            return 1
    leave_desktop()
    # the clipboard daemon (started with the VM) reads the port: take it over for the run
    subprocess.run([sys.executable, 'scripts/vmclip.py', 'stop'], capture_output=True)
    serial = vmclip.Port()
    time.sleep(3)
    typed(serial, 'sh /usr/share/smoke.sh')
    seen, passed, failed, done, started = b'', 0, [], False, False
    deadline = time.time() + 600
    again = time.time() + 20
    while not done and time.time() < deadline:
        if not started and time.time() > again:      # still in the desktop (a lost click): once more
            leave_desktop()
            typed(serial, 'sh /usr/share/smoke.sh')
            again = time.time() + 45
        data = received(serial)
        if not data:
            continue
        seen += data
        *lines, seen = seen.split(b'\n')
        for raw in lines:
            line = raw.decode('utf-8', 'replace').strip()
            # the firmware's own console output shares the port: look for the markers inside the line
            for mark in ('PASS ', 'FAIL ', 'SMOKE '):
                if mark in line:
                    line = line[line.index(mark):]
                    break
            else:
                continue
            print(line)
            started = True
            passed += line.startswith('PASS ')
            if line.startswith('FAIL '):
                failed.append(line)
            if line == 'SMOKE DONE':
                # Ctrl-C ends a whole script, so this check is typed from here
                typed(serial, 'crash spin > /dev/null')
                time.sleep(2)
                serial.sendall(b'\nNTR? ctrl-c\n')
                time.sleep(2)
                typed(serial, 'echo "SMOKE SPIN $?" | sertx')
            if line.startswith('SMOKE SPIN '):
                done = True
                if line == 'SMOKE SPIN 130':
                    passed += 1
                    print('PASS Ctrl-C stops a computing program')
                else:
                    failed.append('FAIL Ctrl-C: ' + line)
                    print(failed[-1])
    if not done:
        os.makedirs('build', exist_ok=True)
        tool('shot', os.path.join(ROOT, 'build/smoke-stuck.png'))
        print('smoke: did not finish; see build/smoke-stuck.png and build/smoke-trace.log')
        trace_dump(serial)
    elif trace_dump(serial):
        passed += 1
        print('PASS the system trace can be read over the serial line')
    else:
        failed.append('FAIL system trace')
        print('FAIL system trace; see build/smoke-trace.log')
    serial.close()
    with open('disk/vmclip.log', 'ab') as log:          # give the port back to the clipboard daemon
        subprocess.Popen([sys.executable, 'scripts/vmclip.py', 'daemon'], stdin=subprocess.DEVNULL, stdout=log, stderr=log,
                         start_new_session=True)
    print(f'smoke: {passed} passed, {len(failed)} failed')
    return 0 if done and passed and not failed else 1


sys.exit(main())
