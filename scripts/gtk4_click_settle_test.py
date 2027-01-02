#!/usr/bin/env python3
"""Real GTK 4/MCP regression for element clicks that return too early.

A GTK 4 button answers its AT-SPI action at once and emits `clicked` 250 ms
later. The click must be over when the tool returns: otherwise the next input
overtakes it, and a second click on the same button is dropped.

Runs on a private Xvfb display and D-Bus session, never on the host desktop.
Needs Xvfb, dbus-run-session, at-spi2-core and GTK 4 PyGObject.
"""
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time

from semantic_click_test import payload, rpc
from socket_fixture import INDICATOR_SOCKET, private_bus_config, socket_tempdir

# Each event with the two elements to click for it, one right after the other.
CASES = (
    ('BUTTON', 'BUTTON_TEST', 'BUTTON_TEST'),
    ('TOGGLE', 'TOGGLE_TEST', 'TOGGLE_TEST'),
    ('RADIO', 'RADIO_TEST', 'RADIO_TEST'),
    ('TAB', 'TAB_TWO_TEST', 'TAB_ONE_TEST'),
)
NAMES = {name for _, *names in CASES for name in names}
REGISTRIES = ('/usr/libexec/at-spi2-registryd', '/usr/lib/at-spi2-core/at-spi2-registryd')
APP = '''import gi
gi.require_version("Gtk", "4.0")
from gi.repository import Gtk, GLib
def log(text):
    print(text, flush=True)
def activate(app):
    window = Gtk.ApplicationWindow(application=app, title="CUL settle test")
    box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
    button = Gtk.Button(label="BUTTON_TEST")
    button.connect("clicked", lambda *_: log("BUTTON"))
    toggle = Gtk.ToggleButton(label="TOGGLE_TEST")
    toggle.connect("toggled", lambda *_: log("TOGGLE"))
    # Toggle groups give their toggle buttons the radio role.
    radio = Gtk.ToggleButton(label="RADIO_TEST", accessible_role=Gtk.AccessibleRole.RADIO)
    radio.connect("toggled", lambda *_: log("RADIO"))
    stack = Gtk.Stack()
    for name in ("TAB_ONE_TEST", "TAB_TWO_TEST"):
        stack.add_titled(Gtk.Label(label="page"), name, name)
    stack.connect("notify::visible-child", lambda *_: log("TAB"))
    tabs = Gtk.StackSwitcher(stack=stack)
    for child in (button, toggle, radio, tabs, stack):
        box.append(child)
    window.set_child(box)
    window.present()
app = Gtk.Application(application_id="dev.avifenesh.CulSettleTest")
app.connect("activate", activate)
app.run(None)
'''


def run_private(binary):
    read, write = os.pipe()
    display = subprocess.Popen(
        ['Xvfb', '-displayfd', str(write), '-screen', '0', '800x600x24', '-nolisten', 'tcp'],
        pass_fds=(write,), stderr=subprocess.DEVNULL)
    os.close(write)
    try:
        with os.fdopen(read) as ready:
            number = ready.readline().strip()
        assert number, 'Xvfb did not start'
        with socket_tempdir('cul-settle-', [f'runtime/{INDICATOR_SOCKET}'], bus_dir='runtime') as tmp:
            env = os.environ.copy()
            for key in ('AT_SPI_BUS_ADDRESS', 'WAYLAND_DISPLAY', 'GSETTINGS_BACKEND', 'XAUTHORITY',
                        'HYPRLAND_INSTANCE_SIGNATURE', 'NIRI_SOCKET', 'UMBRIEL_SOCKET',
                        'SWAYSOCK', 'I3SOCK'):
                env.pop(key, None)
            env.update(CUL_SETTLE_PRIVATE_BUS='1', DISPLAY=f':{number}', GDK_BACKEND='x11',
                       GSK_RENDERER='cairo', XDG_CONFIG_HOME=f'{tmp}/config',
                       XDG_RUNTIME_DIR=f'{tmp}/runtime', GIO_USE_VFS='local',
                       CU_DISABLE_ABS_POINTER='1', YDOTOOL_SOCKET=f'{tmp}/no-pointer.sock',
                       XDG_SESSION_TYPE='x11', XDG_CURRENT_DESKTOP='Openbox',
                       XDG_SESSION_DESKTOP='openbox', DESKTOP_SESSION='openbox')
            for folder in ('config', 'runtime'):
                Path(tmp, folder).mkdir(mode=0o700)
            config = private_bus_config(Path(tmp, 'bus.conf'), Path(tmp, 'runtime'),
                                        services=('ca.desrt.dconf', 'org.a11y.Bus'))
            session = subprocess.Popen(
                ['dbus-run-session', '--config-file', str(config), '--',
                 '/usr/bin/python3', __file__, binary], env=env, start_new_session=True)
            try:
                assert session.wait(timeout=90) == 0, 'private session failed'
            finally:
                try:
                    os.killpg(session.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                session.wait()
    finally:
        display.terminate()
        display.wait()


def check(binary):
    subprocess.run(['gsettings', 'set', 'org.gnome.desktop.interface',
                    'toolkit-accessibility', 'true'], check=True)
    address = subprocess.run(
        ['gdbus', 'call', '--session', '--dest', 'org.a11y.Bus', '--object-path', '/org/a11y/bus',
         '--method', 'org.a11y.Bus.GetAddress'], check=True, capture_output=True, text=True,
    ).stdout.split("'")[1]
    # dbus-broker starts the registry through systemd, which a private session
    # does not have. A second registry on a bus that has one exits by itself.
    registry = next((path for path in REGISTRIES if os.path.exists(path)), None)
    if registry:
        subprocess.Popen([registry], env={**os.environ, 'DBUS_SESSION_BUS_ADDRESS': address,
                                          'AT_SPI_BUS_ADDRESS': address})
        time.sleep(.5)
    ids = iter(range(1, 1000))
    failures = []
    with tempfile.TemporaryFile() as evidence:
        app = subprocess.Popen(['/usr/bin/python3', '-c', APP], stdout=evidence)
        mcp = subprocess.Popen([binary, 'mcp'], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)

        def call(name, **arguments):
            return payload(rpc(mcp, {'jsonrpc': '2.0', 'id': next(ids), 'method': 'tools/call',
                                     'params': {'name': name, 'arguments': arguments}}))

        def events():
            # The app writes through the same file offset, so never move it.
            return os.pread(evidence.fileno(), 65536, 0).decode().split()

        try:
            rpc(mcp, {'jsonrpc': '2.0', 'id': next(ids), 'method': 'initialize', 'params': {
                'protocolVersion': '2024-11-05', 'capabilities': {},
                'clientInfo': {'name': 'gtk4-click-settle', 'version': '1'}}})
            rpc(mcp, {'jsonrpc': '2.0', 'method': 'notifications/initialized'})
            index = {}
            for _ in range(50):
                state = call('get_app_state', pid=app.pid, include_screenshot=False)
                index = {n.get('name'): n['index'] for n in state['accessibility_tree']
                         if n.get('name') in NAMES and 'click' in (n.get('actions') or [])}
                if len(index) == len(NAMES):
                    break
                time.sleep(.2)
            assert len(index) == len(NAMES), state
            for tool in ('click', 'perform_action'):
                for event, *names in CASES:
                    before = events().count(event)
                    started = time.monotonic()
                    # Two in a row, as in a run_batch.
                    counts = []
                    for name in names:
                        result = call(tool, element_index=index[name])
                        assert result['ok'], result
                        counts.append(events().count(event) - before)
                    took = (time.monotonic() - started) / 2
                    print(f'{tool} {event}: handled when the call returned {counts}, {took * 1000:.0f} ms per call', flush=True)
                    if counts != [1, 2]:
                        failures.append(f'{tool} {event} {counts}')
                    time.sleep(.6)
            assert not failures, f'clicks not handled when the tool returned: {failures}'
        finally:
            for proc in (mcp, app):
                proc.terminate()
                try:
                    proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait()


if __name__ == '__main__':
    target = str(Path(sys.argv[1]).resolve())
    if os.environ.get('CUL_SETTLE_PRIVATE_BUS'):
        check(target)
    else:
        run_private(target)
