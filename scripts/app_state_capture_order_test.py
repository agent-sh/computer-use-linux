#!/usr/bin/python3
# SPDX-License-Identifier: MIT
"""Targeted reads must refuse or capture only the resolved window.

A targeted call for an unfocused window used to capture the whole desktop and
only then refuse, so a portal session raised a consent prompt and grabbed every
monitor for nothing. This drives the real MCP server against a fixture Hyprland
window registry (a fake hyprctl) and a fixture gnome-screenshot that logs each
capture. A fixture COSMIC helper also checks that a covered-window capture
uses the target id without activation or a desktop screenshot. The private
D-Bus session has no service directories, and display, Wayland and AT-SPI
variables are removed.
"""
import json
import os
from pathlib import Path
import select
import signal
import struct
import subprocess
import sys
import tempfile
import time
import unittest
import zlib

from socket_fixture import INDICATOR_SOCKET, TEMPDIR_NAME, private_bus_config, socket_tempdir

SERVER = str(Path(sys.argv[1]).resolve())
TARGET = 0x5000
OTHER = 0x6000


def stop(proc):
    proc.terminate()
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait(timeout=5)
    for pipe in (proc.stdin, proc.stdout):
        if pipe:
            pipe.close()


def rpc(proc, ident, method, params):
    proc.stdin.write(json.dumps(dict(jsonrpc='2.0', id=ident, method=method, params=params))+'\n')
    proc.stdin.flush()
    deadline = time.monotonic()+30
    while time.monotonic() < deadline:
        if select.select([proc.stdout], [], [], .1)[0]:
            line = proc.stdout.readline()
            if not line:
                raise RuntimeError('MCP exited')
            response = json.loads(line)
            if response.get('id') == ident:
                assert 'error' not in response, response
                return response['result']
    raise TimeoutError(method)


def client(address, title, focused):
    return dict(address=hex(address), mapped=True, hidden=False, at=[0, 0], size=[2, 2],
        workspace=dict(id=1, name='1'), monitor=0, **{'class': 'fixture.App'}, title=title,
        pid=os.getpid(), xwayland=False, focusHistoryID=0 if focused else 1)


class CaptureOrderTests(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory(dir=sys.argv[3])))
        self.capture_log = self.root/'capture.log'
        self.env = dict(os.environ, XDG_RUNTIME_DIR=str(self.root),
            XDG_CURRENT_DESKTOP='Hyprland', XDG_SESSION_TYPE='wayland',
            XDG_SESSION_ID='fixture',
            HYPRLAND_INSTANCE_SIGNATURE='fixture',
            XDG_CACHE_HOME=str(self.root/'cache'), XDG_CONFIG_HOME=str(self.root/'config'),
            CU_DISABLE_ABS_POINTER='1', COMPUTER_USE_LINUX_INDICATOR='0',
            COMPUTER_USE_LINUX_SCREENSHOT_BACKEND='gnome-screenshot',
            PATH=str(self.root)+':/usr/bin:/bin')
        for name in ('DISPLAY', 'WAYLAND_DISPLAY', 'AT_SPI_BUS_ADDRESS', 'NIRI_SOCKET',
                     'SWAYSOCK', 'I3SOCK', 'COMPUTER_USE_LINUX_HYPRLAND_BACKGROUND'):
            self.env.pop(name, None)
        for name in ('systemctl', 'gdbus', 'xdotool', 'wtype', 'xrandr', 'ydotool', 'ydotoold',
                     'grim', 'kscreen-doctor', 'swaymsg', 'i3-msg', 'niri'):
            self.command(name, '#!/bin/sh\nexit 1\n')

        def chunk(kind, data):
            return struct.pack('!I', len(data))+kind+data+struct.pack('!I', zlib.crc32(kind+data))
        png = b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR', struct.pack('!IIBBBBB', 2, 2, 8, 2, 0, 0, 0))
        png += chunk(b'IDAT', zlib.compress(b'\0'+b'\0'*6+b'\0'+b'\0'*6))+chunk(b'IEND', b'')
        (self.root/'screen.png').write_bytes(png)
        self.command('gnome-screenshot', '#!/usr/bin/python3\nimport shutil,sys,time\n'
            'if "--version" in sys.argv: print("gnome-screenshot fixture"); sys.exit(0)\n'
            f'with open({str(self.capture_log)!r}, "a") as f: f.write(str(time.monotonic())+"\\n")\n'
            f'shutil.copyfile({str(self.root/"screen.png")!r},sys.argv[-1])\n')
        self.clients_json = self.root/'clients.json'
        self.command('hyprctl', '#!/usr/bin/python3\nimport json,sys\n'
            'args=[a for a in sys.argv[1:] if a!="-j"]\n'
            'if args[:1]==["-i"]: args=args[2:]\n'
            f'if args==["clients"]: print(open({str(self.clients_json)!r}).read())\n'
            'elif args==["monitors"]: print(json.dumps([{"id":0,"name":"FIX-1","x":0,"y":0,'
            '"width":2,"height":2,"scale":1.0,"focused":True,"activeWorkspace":{"id":1}}]))\n'
            'else: sys.exit(1)\n')

    def command(self, name, text):
        path = self.root/name
        path.write_text(text)
        path.chmod(0o700)

    def captures(self):
        return self.capture_log.read_text().count('\n') if self.capture_log.exists() else 0

    def tool(self, name, arguments):
        proc = subprocess.Popen([SERVER, 'mcp'], env=self.env, stdin=subprocess.PIPE,
            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        self.addCleanup(stop, proc)
        rpc(proc, 1, 'initialize', dict(protocolVersion='2025-06-18', capabilities={},
            clientInfo=dict(name='capture-order-fixture', version='0')))
        proc.stdin.write(json.dumps(dict(jsonrpc='2.0', method='notifications/initialized'))+'\n')
        proc.stdin.flush()
        return rpc(proc, 2, 'tools/call', dict(name=name, arguments=arguments))

    def app_state(self, target_focused, target=TARGET):
        self.clients_json.write_text(json.dumps([
            client(TARGET, 'fixture target', target_focused),
            client(OTHER, 'fixture other', not target_focused)]))
        result = self.tool('get_app_state',
            dict(window_id=target, include_screenshot=True, max_nodes=1))
        return result.get('structuredContent') or {}

    def cosmic_helper(self, capture_succeeds=True, focused=False, hidden=False):
        self.env['XDG_CURRENT_DESKTOP'] = 'COSMIC'
        self.env['COMPUTER_USE_LINUX_COSMIC_HELPER'] = str(self.root/'cosmic-helper')
        self.cosmic_log = self.root/'cosmic.log'
        window = dict(window_id=TARGET, title='fixture covered', app_id='fixture.app',
            focused=focused, hidden=hidden, backend='cosmic-wayland',
            bounds=dict(x=0, y=0, width=2, height=2))
        self.command('cosmic-helper', '#!/usr/bin/python3\nimport json,sys\n'
            'from pathlib import Path\n'
            f'with Path({str(self.cosmic_log)!r}).open("a") as f: f.write(" ".join(sys.argv[1:])+"\\n")\n'
            'if sys.argv[1:] == ["list-windows"]: '
            f'print(json.dumps([{window!r}]))\n'
            'elif sys.argv[1:] == ["probe"]: '
            'print(json.dumps(dict(ok=True, can_list_windows=True, can_activate_windows=True, detail="fixture")))\n'
            'elif sys.argv[1:] == ["monitor-layout"]: '
            'print(json.dumps([dict(x=0, y=0, width=2, height=2, scale=1.0)]))\n'
            f'elif sys.argv[1:] == ["capture-window", "--window-id", "{TARGET}"]:\n'
            f'    if {capture_succeeds!r}: sys.stdout.buffer.write(Path({str(self.root/"screen.png")!r}).read_bytes())\n'
            '    else: sys.exit("fixture toplevel image source protocol is unavailable")\n'
            'else: sys.exit(1)\n')

    def test_unfocused_target_refuses_without_capturing(self):
        state = self.app_state(target_focused=False)
        self.assertEqual((state.get('window_context') or {}).get('window_id'), TARGET, state)
        self.assertIn('already be focused', state.get('screenshot_error') or '', state)
        self.assertIsNone(state.get('screenshot'), state)
        self.assertEqual(self.captures(), 0, 'the desktop was captured before refusing')

    def test_focused_target_still_captures(self):
        # Control: proves the fixture capture path is live, so a zero count
        # above means the refusal happened before capture.
        state = self.app_state(target_focused=True)
        self.assertEqual(self.captures(), 1, state)

    def test_unresolved_target_refuses_without_capturing(self):
        state = self.app_state(target_focused=True, target=1)
        self.assertIn('requires a resolved window', state.get('screenshot_error') or '', state)
        self.assertEqual(self.captures(), 0)

    def test_cosmic_covered_window_uses_only_direct_capture(self):
        self.cosmic_helper()
        state = self.app_state(target_focused=False)
        self.assertFalse(state['window_context']['focused'])
        screenshot = self.tool('screenshot', dict(window_id=TARGET, raise_window=False))
        caption = json.loads(screenshot['content'][1]['text'])
        self.assertFalse(caption['window_raised'])
        self.assertFalse(caption['cropped_to_window'])
        for metadata in (state['screenshot'], caption):
            self.assertEqual(metadata['source'], 'cosmic-wayland-toplevel')
            self.assertEqual(metadata['coordinate_space'], 'window')
            self.assertEqual((metadata['coordinate_width'], metadata['coordinate_height']), (2, 2))
        calls = self.cosmic_log.read_text().splitlines()
        self.assertEqual(calls.count(f'capture-window --window-id {TARGET}'), 2)
        self.assertFalse(any(call.startswith('activate-window') for call in calls), calls)
        self.assertEqual(self.captures(), 0)

    def test_cosmic_capture_failure_refuses_without_desktop_fallback(self):
        self.cosmic_helper(capture_succeeds=False)
        state = self.app_state(target_focused=False)
        self.assertIn('toplevel image source protocol is unavailable', state['screenshot_error'])
        self.assertIsNone(state['screenshot'])
        screenshot = self.tool('screenshot', dict(window_id=TARGET, raise_window=False))
        self.assertTrue(screenshot['isError'])
        self.assertIn('toplevel image source protocol is unavailable', screenshot['content'][0]['text'])
        self.assertEqual(self.captures(), 0)

    def test_cosmic_focused_app_state_uses_legacy_capture_path(self):
        self.cosmic_helper(capture_succeeds=False, focused=True)
        state = self.app_state(target_focused=True)
        self.assertTrue(state['window_context']['focused'])
        self.assertEqual(self.captures(), 1, state)
        self.assertIsNone(state['screenshot_error'], state)
        self.assertEqual(state['screenshot']['source'], 'gnome-screenshot')
        self.assertNotEqual(state['screenshot'].get('coordinate_space'), 'window')
        self.assertFalse(any(call.startswith('capture-window')
            for call in self.cosmic_log.read_text().splitlines()))

    def test_cosmic_focused_screenshot_keeps_display_crop_without_raising(self):
        self.cosmic_helper(capture_succeeds=False, focused=True)
        screenshot = self.tool('screenshot', dict(window_id=TARGET, raise_window=False))
        self.assertFalse(screenshot.get('isError'), screenshot)
        caption = json.loads(screenshot['content'][1]['text'])
        self.assertEqual(caption['source'], 'gnome-screenshot')
        self.assertTrue(caption['cropped_to_window'])
        self.assertNotIn('coordinate_space', caption)
        self.assertEqual(self.captures(), 1)
        calls = self.cosmic_log.read_text().splitlines()
        self.assertFalse(any(call.startswith(('capture-window', 'activate-window')) for call in calls))

    def test_cosmic_hidden_window_frame_has_staleness_note(self):
        self.cosmic_helper(hidden=True)
        state = self.app_state(target_focused=False)
        self.assertIn('last rendered frame may be stale', state['message'])
        screenshot = self.tool('screenshot', dict(window_id=TARGET, raise_window=False))
        caption = json.loads(screenshot['content'][1]['text'])
        self.assertIn('last rendered frame may be stale', caption['hidden_workspace_note'])

    def test_cosmic_lock_marker_refuses_window_capture(self):
        self.cosmic_helper()
        (self.root/'cosmic-greeter-fixture.lock').touch()
        self.assert_cosmic_capture_refused('session is locked')

    def test_cosmic_lock_marker_refuses_capture_from_another_login(self):
        self.cosmic_helper()
        (self.root/'cosmic-greeter-desktop.lock').touch()
        self.assert_cosmic_capture_refused('session is locked')

    def test_cosmic_capture_without_session_id_checks_runtime_markers(self):
        self.cosmic_helper()
        del self.env['XDG_SESSION_ID']
        (self.root/'unrelated.lock').touch()
        state = self.app_state(target_focused=False)
        self.assertIsNone(state['screenshot_error'], state)
        self.assertEqual(state['screenshot']['source'], 'cosmic-wayland-toplevel')
        self.cosmic_log.unlink()
        (self.root/'cosmic-greeter-desktop.lock').touch()
        self.assert_cosmic_capture_refused('session is locked')

    def test_cosmic_invalid_runtime_directory_refuses_window_capture(self):
        self.cosmic_helper()
        self.env['XDG_RUNTIME_DIR'] = str(self.root/'screen.png')
        self.assert_cosmic_capture_refused('could not read XDG_RUNTIME_DIR')

    def assert_cosmic_capture_refused(self, reason):
        state = self.app_state(target_focused=False)
        self.assertIn(reason, state['screenshot_error'] or '')
        self.assertIsNone(state['screenshot'])
        screenshot = self.tool('screenshot', dict(window_id=TARGET, raise_window=False))
        self.assertTrue(screenshot['isError'])
        self.assertIn(reason, screenshot['content'][0]['text'])
        self.assertFalse(any(call.startswith('capture-window')
            for call in self.cosmic_log.read_text().splitlines()))
        self.assertEqual(self.captures(), 0)


if __name__ == '__main__':
    if len(sys.argv) > 2 and sys.argv[2] == '--private':
        result = unittest.main(argv=[sys.argv[0]], exit=False).result
        raise SystemExit(0 if result.wasSuccessful() else 1)
    # Each test's directory is the server's runtime dir, where its capture
    # handshake names the overlay socket, the longest one here.
    with socket_tempdir('cul-capture-', [f'{TEMPDIR_NAME}/{INDICATOR_SOCKET}'],
                        bus_dir='') as directory:
        env = dict(os.environ, XDG_RUNTIME_DIR=directory)
        config = private_bus_config(Path(directory)/'bus.conf', directory)
        proc = subprocess.Popen(['dbus-run-session', '--config-file', str(config), '--', '/usr/bin/python3',
            __file__, SERVER, '--private', directory], env=env, start_new_session=True)
        try:
            raise SystemExit(proc.wait(timeout=120))
        finally:
            try:
                os.killpg(proc.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
