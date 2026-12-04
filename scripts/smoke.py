#!/usr/bin/env python3
"""Smoke test on the real VM:  scripts/smoke.py   (or `make smoke`). Exit 0 = every check passed.

Updates the disk, boots the Nova VM (it is powered off first), leaves the desktop, runs /usr/share/smoke.sh and reads the
report from the VM's serial port (disk/nova-serial.sock). Then checks that Ctrl-C stops a computing program."""
import os, socket, subprocess, sys, time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
os.chdir(ROOT)


def vm(*args):
    return subprocess.run(['VBoxManage', 'controlvm', 'Nova', *args], capture_output=True)


def typed(text):
    vm('keyboardputstring', text)
    vm('keyboardputscancode', '1c', '9c')


def trace_dump(serial):
    """Ask the kernel for its system trace over the serial line; the lines go to build/smoke-trace.log. True = complete."""
    serial.sendall(b'\nNTR? dump\n')
    data, deadline = b'', time.time() + 30
    while time.time() < deadline and b'NTR end' not in data:
        try:
            data += serial.recv(4096)
        except socket.timeout:
            pass
    os.makedirs('build', exist_ok=True)
    open('build/smoke-trace.log', 'wb').write(data)
    return b'NTR end' in data and b'heartbeat' in data and b'program crash.efi spin' in data


def main():
    vm('poweroff')
    time.sleep(4)
    for cmd in (['./scripts/make-disk.sh'], ['./scripts/run-vbox.sh'], [sys.executable, 'scripts/vmwait.py', '150']):
        if subprocess.run(cmd, capture_output=True).returncode:
            print('smoke: failed to', cmd[-1] if cmd[-1].endswith('.sh') else 'boot')
            return 1
    for y in ('30', '644'):                 # Nova menu, Exit Nova
        x = '80' if y == '30' else '144'
        subprocess.run([sys.executable, 'scripts/vmmouse.py', 'click', x, y], capture_output=True)
        time.sleep(1.5)
    # the clipboard daemon (started with the VM) holds the port: take it over for the run
    subprocess.run([sys.executable, 'scripts/vmclip.py', 'stop'], capture_output=True)
    serial = socket.socket(socket.AF_UNIX)
    serial.connect('disk/nova-serial.sock')
    serial.settimeout(1)
    time.sleep(3)
    typed('sh /usr/share/smoke.sh')
    seen, passed, failed, done, started = b'', 0, [], False, False
    deadline = time.time() + 240
    again = time.time() + 15
    while not done and time.time() < deadline:
        if not started and time.time() > again:      # typed before the console was ready: once more
            typed('')
            typed('sh /usr/share/smoke.sh')
            again = time.time() + 30
        try:
            seen += serial.recv(4096)
        except socket.timeout:
            continue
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
                typed('crash spin > /dev/null')
                time.sleep(2)
                vm('keyboardputscancode', '1d', '2e', 'ae', '9d')
                time.sleep(2)
                typed('echo "SMOKE SPIN $?" | sertx')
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
        vm('screenshotpng', os.path.join(ROOT, 'build/smoke-stuck.png'))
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
