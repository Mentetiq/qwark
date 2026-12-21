#!/usr/bin/env python3
"""Native desktop smoke test for the shipped Qwark tray-flyout exe.

Launches the real `qwark.exe` (default the shipped `Qwark.exe` in the project
root) against a throw-away data directory and a local mock upstream, then drives
the actual WebView2 window through its DevTools endpoint. This is the only test
that exercises the desktop shell end to end:

  first-run onboarding window (on the taskbar / in Alt+Tab while open, flush
  with no clipped shadow "frame") -> resting state (window hidden, mascot lives
  as a promoted tray icon on the Windows 11 taskbar, nothing on the taskbar /
  Alt+Tab) -> the app promotes its own tray icon -> system-wide Ctrl+Alt+Q ->
  instant panel flyout directly above the tray icon (checked against the work
  area): full-bleed card, visible tail at the tray icon, no frame, toasts below
  the header -> RustonOS-style settings window (in Alt+Tab, Alt+Tab screenshot)
  -> single key save/test -> neural Piper WAV over Tauri IPC -> real HKCU Run
  autostart round-trip -> streamed chat via Tauri events -> cooperative Stop ->
  Replay at the default volume 0 -> due reminder opens a notice bubble above
  the tray (never on the taskbar) -> second launch wakes the running instance
  (with the entrance motion) -> no listening ports -> quit -> second launch on
  a simulated Russian system starts in Russian automatically.

    python replica/scripts/native_smoke.py --exe Qwark.exe

The temporary data directory and the registry autostart value are cleaned up;
the autostart value is only touched if the test itself turned it on.
"""
from __future__ import annotations

import argparse
import ctypes
import json
import os
import shutil
import socket
import sqlite3
import subprocess
import sys
import tempfile
import time
import urllib.request
from datetime import datetime, timedelta, timezone
from pathlib import Path

from playwright.sync_api import sync_playwright

sys.path.insert(0, str(Path(__file__).resolve().parent))
from e2e import (  # noqa: E402
    LONG_ANSWER,
    ROOT,
    VALID_GROQ_KEY,
    assistant_count,
    check,
    collect_logs,
    dismiss_error_toasts,
    log,
    send,
    wait_for_reply,
    wait_toasts_gone,
    wait_until,
)

RUN_KEY = r"Software\Microsoft\Windows\CurrentVersion\Run"
RUN_VALUE = "Qwark"
NOTIFY_KEY = r"Control Panel\NotifyIconSettings"
REPORT: list[str] = []


def note(message: str) -> None:
    REPORT.append(message)
    log(message)


def free_port() -> int:
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return int(sock.getsockname()[1])


def read_run_value() -> str | None:
    import winreg

    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN_KEY) as key:
            value, _ = winreg.QueryValueEx(key, RUN_VALUE)
            return str(value)
    except FileNotFoundError:
        return None


def delete_run_value() -> None:
    import winreg

    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN_KEY, 0, winreg.KEY_SET_VALUE) as key:
            winreg.DeleteValue(key, RUN_VALUE)
    except FileNotFoundError:
        pass


# ---------------------------------------------- Windows 11 tray-icon promotion

def notify_icon_entries(exe: Path) -> list[str] | None:
    """NotifyIconSettings subkeys that belong to exe; None when the key does not exist."""
    import winreg

    try:
        root = winreg.OpenKey(winreg.HKEY_CURRENT_USER, NOTIFY_KEY)
    except FileNotFoundError:
        return None
    names: list[str] = []
    index = 0
    while True:
        try:
            name = winreg.EnumKey(root, index)
        except OSError:
            break
        index += 1
        try:
            with winreg.OpenKey(root, name) as sub:
                path, _ = winreg.QueryValueEx(sub, "ExecutablePath")
            if str(path).strip('"').lower() == str(exe).lower():
                names.append(name)
        except OSError:
            continue
    return names


def reset_promotion(exe: Path) -> None:
    import winreg

    for name in notify_icon_entries(exe) or []:
        try:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, f"{NOTIFY_KEY}\\{name}", 0, winreg.KEY_SET_VALUE) as sub:
                winreg.DeleteValue(sub, "IsPromoted")
        except OSError:
            pass


def is_promoted(exe: Path) -> bool:
    import winreg

    for name in notify_icon_entries(exe) or []:
        try:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, f"{NOTIFY_KEY}\\{name}") as sub:
                value, _ = winreg.QueryValueEx(sub, "IsPromoted")
            if int(value) == 1:
                return True
        except OSError:
            continue
    return False


def read_clipboard_text() -> str:
    """Read CF_UNICODETEXT from the Windows clipboard (retries while it is busy)."""
    user32 = ctypes.windll.user32
    kernel32 = ctypes.windll.kernel32
    kernel32.GlobalLock.restype = ctypes.c_void_p
    kernel32.GlobalLock.argtypes = [ctypes.c_void_p]
    kernel32.GlobalUnlock.argtypes = [ctypes.c_void_p]
    user32.GetClipboardData.restype = ctypes.c_void_p
    user32.GetClipboardData.argtypes = [ctypes.c_uint]
    user32.OpenClipboard.argtypes = [ctypes.c_void_p]
    opened = False
    for _ in range(20):
        if user32.OpenClipboard(None):
            opened = True
            break
        time.sleep(0.05)
    if not opened:
        return ""
    try:
        handle = user32.GetClipboardData(13)  # CF_UNICODETEXT
        if not handle:
            return ""
        pointer = kernel32.GlobalLock(handle)
        if not pointer:
            return ""
        try:
            return ctypes.wstring_at(pointer)
        finally:
            kernel32.GlobalUnlock(handle)
    finally:
        user32.CloseClipboard()


def send_global_hotkey() -> None:
    """Press Ctrl+Alt+Q through the OS so the registered system-wide hotkey fires."""
    user32 = ctypes.windll.user32
    vk_control, vk_menu, vk_q, key_up = 0x11, 0x12, 0x51, 0x0002
    for vk in (vk_control, vk_menu, vk_q):
        user32.keybd_event(vk, 0, 0, 0)
        time.sleep(0.06)
    for vk in (vk_q, vk_menu, vk_control):
        user32.keybd_event(vk, 0, key_up, 0)
        time.sleep(0.06)


def hotkey_until_mode(page, mode: str, attempts: int = 3, timeout: int = 3000) -> dict:
    """Press the OS-level hotkey until the page reports the expected window mode."""
    last_error: Exception | None = None
    for _ in range(attempts):
        send_global_hotkey()
        try:
            wait_until(
                page,
                "(m) => document.documentElement.dataset.winMode === m",
                timeout=timeout,
                arg=mode,
            )
            page.wait_for_timeout(300)
            return window_state(page)
        except AssertionError as error:
            last_error = error
            page.wait_for_timeout(400)
    raise AssertionError(f"global hotkey did not switch the flyout to {mode}: {last_error}")


def listening_tcp_ports(pid: int) -> list[str]:
    ports: list[str] = []
    for family in ("TCP", "TCPv6"):
        out = subprocess.run(
            ["netstat", "-ano", "-p", family], capture_output=True, text=True, errors="replace"
        ).stdout
        for line in out.splitlines():
            parts = line.split()
            if len(parts) >= 5 and parts[0].upper() == "TCP" and parts[3].upper() == "LISTENING":
                if parts[4] == str(pid):
                    ports.append(parts[1])
    return ports


def wait_for_target(cdp_port: int, proc: subprocess.Popen, timeout: float = 30.0) -> dict:
    deadline = time.time() + timeout
    while time.time() < deadline:
        if proc.poll() is not None:
            raise RuntimeError(f"Qwark.exe exited early with code {proc.returncode}")
        try:
            with urllib.request.urlopen(f"http://127.0.0.1:{cdp_port}/json/list", timeout=2) as resp:
                targets = json.loads(resp.read().decode("utf-8"))
            for target in targets:
                if target.get("type") == "page" and str(target.get("url", "")).startswith("http"):
                    return target
        except Exception:
            pass
        time.sleep(0.4)
    raise RuntimeError("WebView2 DevTools target did not appear")


def open_section(page, section: str) -> None:
    page.locator(f'[data-action="settings-section"][data-section="{section}"]').click()
    page.wait_for_timeout(450)


def window_state(page) -> dict:
    return page.evaluate(
        "({mode: document.documentElement.dataset.winMode || '', w: innerWidth, h: innerHeight})"
    )


def shell_state(page) -> dict:
    """Native window state straight from the shell (visible/size/position in logical px)."""
    return page.evaluate("() => window.__TAURI__.core.invoke('qwark_shell_state')")


def wait_mode(page, mode: str, timeout: int = 8000) -> dict:
    wait_until(
        page,
        "(m) => document.documentElement.dataset.winMode === m",
        timeout=timeout,
        arg=mode,
    )
    page.wait_for_timeout(300)
    return window_state(page)


def wait_hidden(page, timeout: int = 8000) -> dict:
    """Wait for the resting state: mode corner and the native window hidden."""
    wait_mode(page, "corner", timeout=timeout)

    def hidden() -> bool:
        try:
            return shell_state(page).get("visible") is False
        except Exception:
            return False

    deadline = time.time() + timeout / 1000.0
    while time.time() < deadline:
        if hidden():
            return shell_state(page)
        page.wait_for_timeout(120)
    raise AssertionError("flyout window did not hide in the resting state")


def shot(page, screens: Path, name: str) -> None:
    page.screenshot(path=str(screens / name), omit_background=True)
    log(f"screenshot {name}")


def watch_panel_enter(page) -> None:
    """Record (in the page) whether the flyout entrance attribute is ever set."""
    page.evaluate("""() => {
      window.__panelEnterSeen = false;
      if (window.__panelEnterObserver) return;
      window.__panelEnterObserver = new MutationObserver(() => {
        if (document.documentElement.dataset.panelEnter === '1') window.__panelEnterSeen = true;
      });
      window.__panelEnterObserver.observe(document.documentElement, {
        attributes: true, attributeFilter: ['data-panel-enter'],
      });
    }""")


def alt_tab_switcher(screens: Path, name: str) -> None:
    """Hold Alt, tap Tab to show the Windows switcher, capture it, then cancel."""
    user32 = ctypes.windll.user32
    vk_menu, vk_tab, vk_escape, key_up = 0x12, 0x09, 0x1B, 0x0002
    user32.keybd_event(vk_menu, 0, 0, 0)
    time.sleep(0.1)
    user32.keybd_event(vk_tab, 0, 0, 0)
    time.sleep(0.08)
    user32.keybd_event(vk_tab, 0, key_up, 0)
    time.sleep(0.9)
    try:
        from PIL import ImageGrab

        ImageGrab.grab(all_screens=True).save(screens / name)
        log(f"screenshot {name}")
    finally:
        user32.keybd_event(vk_escape, 0, 0, 0)
        time.sleep(0.1)
        user32.keybd_event(vk_escape, 0, key_up, 0)
        time.sleep(0.2)
        user32.keybd_event(vk_menu, 0, key_up, 0)
        time.sleep(0.2)


def css_shadow(page, selector: str) -> str:
    return page.evaluate("(sel) => getComputedStyle(document.querySelector(sel)).boxShadow", selector)


def build_env(data_dir: Path, mock_url: str, cdp_port: int, system_language: str = "en") -> dict:
    env = os.environ.copy()
    env.update({
        "QWARK_INSECURE_MEMORY_SECRETS": "1",
        "QWARK_RS_DATA_DIR": str(data_dir),
        "QWARK_SYSTEM_LANGUAGE": system_language,
        "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS": f"--remote-debugging-port={cdp_port} --remote-allow-origins=*",
        "QWARK_GROQ_BASE_URL": mock_url + "/groq",
        "QWARK_OPENROUTER_BASE_URL": mock_url + "/openrouter",
        "QWARK_OPENAI_BASE_URL": mock_url + "/openai",
        "QWARK_OLLAMA_BASE_URL": mock_url + "/local",
        "QWARK_GITHUB_API_URL": mock_url + "/github",
        "QWARK_GEO_BASE_URL": mock_url + "/geo",
        "QWARK_FORECAST_BASE_URL": mock_url,
        "RUST_LOG": "qwark=info",
    })
    return env


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--exe", default=str(ROOT / "Qwark.exe"))
    parser.add_argument("--screens", default=str(ROOT / "replica" / "clone-screens"))
    parser.add_argument("--report", default=str(ROOT / "replica" / "native-smoke-report.txt"))
    args = parser.parse_args()

    exe = Path(args.exe).resolve()
    screens = Path(args.screens).resolve()
    screens.mkdir(parents=True, exist_ok=True)
    check(exe.exists(), f"native exe not found: {exe}. Run `cargo build --release --bin qwark` first.")
    expected_value = f'"{exe}"'

    from e2e import start_mock

    temp_root = Path(tempfile.mkdtemp(prefix="qwark-native-"))
    data_dir = temp_root / "data"
    mock_server, mock_url, mock = start_mock()
    cdp_port = free_port()
    env = build_env(data_dir, mock_url, cdp_port, "en")
    reset_promotion(exe)
    log_file = open(temp_root / "qwark-native.log", "wb")
    proc = subprocess.Popen([str(exe)], env=env, stdout=log_file, stderr=subprocess.STDOUT)
    autostart_touched = False
    ok = False
    try:
        target = wait_for_target(cdp_port, proc)
        note(f"native window loaded {target['url']} (pid {proc.pid})")
        with sync_playwright() as p:
            browser = p.chromium.connect_over_cdp(f"http://127.0.0.1:{cdp_port}")
            ctx = browser.contexts[0]
            page = ctx.pages[0] if ctx.pages else ctx.wait_for_event("page")
            logs = collect_logs(page)

            # ---- first run: centred onboarding window with a custom drag bar ----
            page.wait_for_selector("#onboardingForm", timeout=20000)
            check(page.evaluate("Boolean(window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.event)"), "Tauri IPC bridge is missing in the window")
            host = page.evaluate("location.host")
            check("tauri.localhost" in host, f"unexpected origin in the desktop window: {host}")
            state = wait_mode(page, "onboarding")
            check(state["w"] >= 880 and state["h"] >= 600, f"onboarding window is not window-sized: {state}")
            native = shell_state(page)
            check(native["visible"] is True, "onboarding window should be visible")
            check(native.get("in_taskbar") is True, "the onboarding window should be on the taskbar and in Alt+Tab while it is open")
            check(page.locator(".desk-titlebar").count() == 1, "onboarding drag bar missing")
            check(page.locator('.desk-titlebar [data-action="win-minimize"]').count() == 1, "onboarding minimize button missing")
            check(page.locator('.desk-titlebar [data-action="win-quit"]').count() == 1, "onboarding close button missing")
            stage_shape = page.evaluate("""() => {
              const b = document.querySelector('.onboarding-stage').getBoundingClientRect();
              return { x: b.x, y: b.y, w: b.width, h: b.height, shadow: getComputedStyle(document.querySelector('.onboarding-stage')).boxShadow };
            }""")
            check(stage_shape["shadow"] == "none", f"onboarding stage must not paint an outer shadow (it would be clipped into a frame): {stage_shape}")
            check(stage_shape["x"] == 0 and stage_shape["y"] == 0 and abs(stage_shape["w"] - state["w"]) <= 1 and abs(stage_shape["h"] - state["h"]) <= 1, f"onboarding stage should fill the window edge to edge: {stage_shape} vs {state}")
            shot(page, screens, "S16-native-onboarding.png")
            alt_tab_switcher(screens, "S16-native-alt-tab.png")
            note(f"first run opened as a centred frameless window ({state['w']}x{state['h']}) with drag bar and window buttons, listed on the taskbar / in Alt+Tab (S16-native-alt-tab.png)")
            note("onboarding stage fills the window flush with its own rounded border; no clipped outer shadow, no system frame")

            boot = page.evaluate("() => window.__TAURI__.core.invoke('qwark_api', { method: 'GET', path: '/api/bootstrap', body: null })")
            settings = boot["data"]["settings"]
            check(settings["ui.interface_language"] == "en", f"default language should be English (simulated en system): {settings['ui.interface_language']}")
            check(settings["speech.voice_language"] == "en" and settings["speech.voice"] == "en-ryan", "default voice should be the English Ryan voice")
            check(settings["speech.volume"] == 0, f"default speech volume should be 0: {settings['speech.volume']}")
            check(boot["data"]["info"]["system_language"] == "en", "system language should be reported as en")
            voices = boot["data"]["voices"]
            check(len(voices) == 20, f"expected 20 neural voices, got {len(voices)}")
            check(len({voice['language'] for voice in voices}) == 16, "expected voices for 16 languages")
            check(boot["data"]["info"]["tts_available"] is True, "Piper runtime should be reported as available")
            note("defaults confirmed: English UI, 20 neural Piper voices in 16 languages, speech volume 0")

            # ---- Windows 11: the app promotes its own tray icon to the taskbar ----
            if notify_icon_entries(exe) is None:
                note("NotifyIconSettings key not present on this Windows build; tray promotion check skipped")
            else:
                deadline = time.time() + 14
                while time.time() < deadline and not is_promoted(exe):
                    time.sleep(0.3)
                check(is_promoted(exe), "the app did not promote its tray icon (IsPromoted) on Windows 11")
                page.wait_for_timeout(1200)
                try:
                    from PIL import ImageGrab

                    image = ImageGrab.grab(all_screens=True)
                    width, height = image.size
                    image.crop((width - 520, height - 70, width, height)).resize((1040, 140)).save(screens / "S16-native-tray.png")
                    log("screenshot S16-native-tray.png")
                except Exception as crop_error:  # noqa: BLE001
                    note(f"taskbar crop skipped: {crop_error}")
                note("tray icon promoted to the taskbar notification area (HKCU NotifyIconSettings IsPromoted = 1)")

            page.locator('input[name="onbMode"][value="keys"]').check(force=True)
            page.locator(".onb-next").click()
            page.wait_for_selector('.onb-step[data-step="2"]')
            page.locator(".onb-next").click()
            page.wait_for_selector('.onb-step[data-step="3"]')
            page.locator(".onb-next").click()

            # ---- after onboarding: resting state, the window hides ----
            hidden = wait_hidden(page)
            check(page.locator("#onboardingForm").count() == 0, "onboarding should be gone in the resting state")
            check(hidden["visible"] is False, "window should be hidden at rest")
            check(hidden.get("in_taskbar") is False, "the hidden window should leave the taskbar and Alt+Tab")
            note("onboarding finished and the window hid itself; the mascot now lives as the tray icon on the taskbar and the app left the taskbar / Alt+Tab")

            # ---- system-wide Ctrl+Alt+Q toggles the flyout above the tray icon ----
            page.wait_for_timeout(400)
            watch_panel_enter(page)
            state = hotkey_until_mode(page, "panel")
            native = shell_state(page)
            check(native["visible"] is True, "panel flyout should be visible after the hotkey")
            check(native.get("in_taskbar") is True, "the open panel should be on the taskbar and in Alt+Tab")
            check(abs(native["width"] - 440) <= 2 and abs(native["height"] - 668) <= 2, f"panel flyout size unexpected: {native}")
            work = page.evaluate("({x: window.screen.availLeft || 0, y: window.screen.availTop || 0, w: window.screen.availWidth, h: window.screen.availHeight, sw: window.screen.width, sh: window.screen.height})")
            work_bottom = work["y"] + work["h"]
            bottom = native["y"] + native["height"]
            check(abs(bottom - (work_bottom - 6)) <= 8, f"panel flyout should sit just above the taskbar: bottom={bottom}, taskbar top={work_bottom}, state={native}")
            check(native["x"] >= work["x"] - 1 and native["x"] + native["width"] <= work["x"] + work["w"] + 1, f"panel flyout leaves the work area horizontally: {native}")
            check(native["x"] + native["width"] > work["x"] + work["w"] * 0.5, f"panel flyout should open near the tray area on the right: {native}")
            tail = page.evaluate("getComputedStyle(document.documentElement).getPropertyValue('--tail-x').trim()")
            check(tail.endswith("px") and float(tail[:-2]) > 0, f"--tail-x was not set by qwark_set_mode: {tail!r}")
            check(page.locator(".panel").count() == 1, "global hotkey did not open the chat panel")
            check(page.locator(".mascot-dock").evaluate("el => getComputedStyle(el).display") == "none", "the old corner mascot must be hidden in the tray-flyout build")
            shape = page.evaluate("""() => {
              const panel = document.querySelector('.panel');
              const b = panel.getBoundingClientRect();
              const s = getComputedStyle(panel);
              const after = getComputedStyle(panel, '::after');
              const head = document.querySelector('.panel-head').getBoundingClientRect();
              const toast = document.querySelector('.toast');
              const dot = document.querySelector('.status-dot');
              const dotStyle = getComputedStyle(dot);
              const status = document.querySelector('.panel-status');
              const active = document.activeElement;
              return {
                x: b.x, y: b.y, w: b.width, h: b.height, shadow: s.boxShadow, overflow: s.overflow,
                tailDisplay: after.display, tailLeft: parseFloat(after.left), tailBottom: parseFloat(after.bottom),
                headBottom: head.bottom, toastTop: toast ? toast.getBoundingClientRect().top : null,
                activeId: active ? active.id : '', panelFocusVisible: panel.matches(':focus-visible'),
                panelOutline: s.outlineStyle, statusOverflow: getComputedStyle(status).overflow,
                dotLeft: dot.getBoundingClientRect().left - status.getBoundingClientRect().left,
                dotRingTop: dotStyle.top,
              };
            }""")
            check(shape["x"] == 0 and shape["y"] == 0 and abs(shape["w"] - native["width"]) <= 1 and abs(shape["h"] - (native["height"] - 14)) <= 1, f"the panel should fill the flyout window (14px kept below for the tail): {shape} vs {native}")
            check(shape["shadow"] == "none", f"the desktop panel must not paint a clipped outer shadow (reads as a frame): {shape['shadow']}")
            check(shape["overflow"] != "hidden", "the panel must not clip its tail")
            check(shape["tailDisplay"] != "none", "the tail is hidden (the 640px phone breakpoint must not apply to the 440px flyout window)")
            check(abs(shape["tailLeft"] - (float(tail[:-2]) - 7)) <= 2, f"tail should be centred on --tail-x={tail}: left={shape['tailLeft']}px")
            check(shape["tailBottom"] <= -7, f"the tail should protrude below the panel: bottom={shape['tailBottom']}px")
            if shape["toastTop"] is not None:
                check(shape["toastTop"] >= shape["headBottom"] - 1, f"panel toasts must sit below the header, not cover it: toast top {shape['toastTop']} vs header bottom {shape['headBottom']}")
            check(page.evaluate("window.__panelEnterSeen === true") is False, "a keyboard (hotkey) open must not play the entrance motion")
            # Focus lands in the composer, never on the panel container (an orange focus outline around the flyout).
            check(shape["activeId"] == "composerInput", f"the composer should take focus when the flyout opens: {shape['activeId']!r}")
            check(shape["panelFocusVisible"] is False and shape["panelOutline"] == "none", f"the panel must never draw a focus outline: focus-visible={shape['panelFocusVisible']} outline={shape['panelOutline']}")
            # The status dot's halo ring must not be clipped by the status row.
            check(shape["statusOverflow"] != "hidden", f"the status row must not clip the status dot ring: overflow={shape['statusOverflow']}")
            check(abs(shape["dotLeft"]) <= 0.6, f"the status dot should sit at the left edge of its row: {shape['dotLeft']}")
            check(shape["dotRingTop"] == "1px", f"the status dot should be nudged 1px down for optical centering: {shape['dotRingTop']}")
            note(f"Ctrl+Alt+Q opened the {native['width']:.0f}x{native['height']:.0f} panel flyout instantly (no keyboard-open animation): {work_bottom - bottom:.0f}px above the taskbar, card flush with the window, visible tail at --tail-x={tail} pointing at the tray icon, no frame, toasts below the header; focus went to the composer, no focus outline produced around the panel, status dot ring unclipped")
            state = hotkey_until_mode(page, "corner")
            hidden = wait_hidden(page)
            check(hidden.get("in_taskbar") is False, "hiding the flyout should remove it from the taskbar and Alt+Tab again")
            note("the hotkey again hid the flyout back to the resting state (taskbar / Alt+Tab clean)")

            # ---- neural voice over Tauri IPC: raw WAV bytes come back from Piper ----
            tts = page.evaluate("""async () => {
              const bytes = await window.__TAURI__.core.invoke('qwark_tts_speak', { text: 'Hello! This is Qwark speaking with a local neural voice.', voice: 'en-ryan' });
              const view = new Uint8Array(bytes);
              const tag = (offset) => String.fromCharCode(view[offset], view[offset + 1], view[offset + 2], view[offset + 3]);
              return { length: view.length, riff: tag(0), wave: tag(8), data: tag(36) };
            }""")
            check(tts["riff"] == "RIFF" and tts["wave"] == "WAVE" and tts["data"] == "data", f"qwark_tts_speak did not return WAV bytes: {tts}")
            check(tts["length"] > 40_000, f"neural voice clip is suspiciously short: {tts['length']} bytes")
            note(f"qwark_tts_speak returned a {tts['length']}-byte WAV synthesized by local Piper (en-ryan)")

            # ---- open the panel with the hotkey, then the settings window ----
            hotkey_until_mode(page, "panel")
            page.wait_for_selector(".panel")
            page.wait_for_selector(".chat-empty")
            wait_toasts_gone(page, 10000)
            page.locator('.panel [data-action="open-settings"]').click()
            page.wait_for_selector("#settingsHeading")
            state = wait_mode(page, "settings", timeout=8000)
            check(state["w"] >= 900 and state["h"] >= 600, f"settings window has an unexpected size: {state}")
            native = shell_state(page)
            check(native["visible"] is True, "settings window should be visible")
            check(page.locator(".desk-titlebar").count() == 1, "settings drag bar missing")
            check(page.locator('.desk-titlebar [data-action="win-close-settings"]').count() == 1, "settings close button missing")
            check(page.locator(".settings-window.has-desk-bar").count() == 1, "settings window is missing the desktop layout")
            check(native.get("in_taskbar") is True, "the settings window should be on the taskbar and in Alt+Tab while it is open")
            settings_shape = page.evaluate("""() => {
              const el = document.querySelector('.settings-window.has-desk-bar');
              const b = el.getBoundingClientRect();
              return { x: b.x, y: b.y, w: b.width, h: b.height, shadow: getComputedStyle(el).boxShadow };
            }""")
            check(settings_shape["shadow"] == "none", f"the settings window must not paint an outer shadow (reads as a frame): {settings_shape}")
            check(settings_shape["x"] == 0 and settings_shape["y"] == 0 and abs(settings_shape["w"] - native["width"]) <= 1 and abs(settings_shape["h"] - native["height"]) <= 1, f"the settings window should fill the native window edge to edge: {settings_shape} vs {native}")
            alt_tab_switcher(screens, "S16-native-alt-tab-settings.png")
            note("settings window is listed on the taskbar / in Alt+Tab while open (S16-native-alt-tab-settings.png), flush with no clipped-shadow frame")

            open_section(page, "models")
            page.wait_for_selector('.key-card[data-key-card="api"]')
            check("Not saved" in page.locator('.key-card[data-key-card="api"]').inner_text(), "key card should start empty (English default)")
            page.locator("#key-input-key").fill(VALID_GROQ_KEY)
            page.locator('[data-action="key-save"]').click()
            wait_until(page, "document.querySelector('.key-card[data-key-card=\"api\"] .key-mask') !== null", timeout=6000)
            card_text = page.locator('.key-card[data-key-card="api"]').inner_text()
            check("7890" in card_text, "saved key mask missing")
            check(VALID_GROQ_KEY not in page.locator("body").inner_text(), "raw key leaked into the native window")
            page.locator('[data-action="key-test"][data-resource="key"]').click()
            page.wait_for_selector("#key-result-key .pill--ok", timeout=8000)
            for provider in ("Groq", "OpenRouter", "Ollama", "OpenAI"):
                check(provider not in page.locator("#settingsContent").inner_text(), f"provider name leaked into models UI: {provider}")
            wait_toasts_gone(page, 6000)
            page.locator(".settings-content").evaluate("el => el.scrollTo(0, 0)")
            shot(page, screens, "S16-native-models.png")
            note(f"settings opened as a centred RustonOS window ({state['w']}x{state['h']}); single key saved, masked and tested")

            page.locator('[data-action="settings-section"][data-section="about"]').click()
            page.wait_for_selector(".about-card")
            check(page.locator('.data-card--danger [data-action="win-quit"]').count() == 1, "About should offer a desktop Quit button")

            previous_value = read_run_value()
            check(previous_value is None or previous_value.strip('"').lower() != str(exe).lower(), "an autostart entry for this exe already exists; clean it up before running the smoke test")
            open_section(page, "automation")
            switch = page.locator('[data-action="toggle-autostart"]')
            switch.wait_for()
            wait_until(page, "document.querySelector('[data-action=\"toggle-autostart\"]').getAttribute('aria-checked') === 'false'", timeout=6000)
            wait_toasts_gone(page, 6000)
            page.locator(".settings-content").evaluate("el => el.scrollTo(0, 0)")
            switch.click()
            autostart_touched = True
            wait_until(page, "document.querySelector('[data-action=\"toggle-autostart\"]').getAttribute('aria-checked') === 'true'", timeout=8000)
            value = read_run_value()
            check(value is not None and value.lower() == expected_value.lower(), f"HKCU Run value unexpected after enabling autostart: {value!r}")
            check("On: Qwark opens when you sign in to Windows." in page.locator("#settingsContent").inner_text(), "autostart card should show the enabled state")
            wait_toasts_gone(page, 6000)
            page.locator(".settings-content").evaluate("el => el.scrollTo(0, 0)")
            shot(page, screens, "S16-native-autostart.png")
            note(f"autostart on wrote HKCU\\...\\Run\\{RUN_VALUE} = {value}")
            page.locator('[data-action="toggle-autostart"]').click()
            wait_until(page, "document.querySelector('[data-action=\"toggle-autostart\"]').getAttribute('aria-checked') === 'false'", timeout=8000)
            check(read_run_value() is None, "HKCU Run value still present after disabling autostart")
            autostart_touched = False
            check("Off: Qwark only opens when you start it yourself." in page.locator("#settingsContent").inner_text(), "autostart card should show the disabled state")
            note("autostart off removed the HKCU Run value")

            page.locator('.desk-titlebar [data-action="win-close-settings"]').click()
            hidden = wait_hidden(page, timeout=8000)
            check(page.locator("#settingsHeading").count() == 0, "closing settings should return to the resting state")
            check(hidden.get("in_taskbar") is False, "after closing settings the hidden window should leave the taskbar / Alt+Tab")
            note("title-bar close hid the window again (resting state: tray icon only, nothing on the taskbar / Alt+Tab)")

            # ---- panel chat: streaming via Tauri events + cooperative Stop ----
            hotkey_until_mode(page, "panel")
            page.wait_for_selector(".panel")
            page.wait_for_selector(".chat-empty")
            reply = send(page, "What time is it?", timeout=15000)
            check(reply.startswith("It's "), f"local time reply unexpected in the native window: {reply!r}")
            reply = send(page, "Расскажи о космосе", timeout=20000)
            check(reply == LONG_ANSWER, f"streamed reply unexpected in native window: {reply!r}")
            with mock.lock:
                streamed = [r for r in mock.llm_requests if r["auth"] == VALID_GROQ_KEY and r["body"].get("stream") is True]
            check(bool(streamed), "mock upstream never received a streaming chat request")
            wait_toasts_gone(page, 6000)
            shot(page, screens, "S16-native-panel.png")
            note("chat streamed into the flyout above the tray icon over Tauri events (qwark:chat)")

            # ---- copy and edit your own messages over the Tauri transport ----
            check(page.locator(".msg--user").count() == 2, "expected two user bubbles in the flyout")
            first_user = page.locator(".msg--user").nth(0)
            second_user = page.locator(".msg--user").nth(1)
            check(first_user.locator('[data-action="edit-message"]').count() == 1, "a user message has no Edit button")
            copy_user = second_user.locator('[data-action="copy-message"]')
            check(copy_user.count() == 1 and copy_user.inner_text().strip() == "Copy", "a user message has no Copy button")
            copy_user.click()
            wait_until(page, "document.querySelectorAll('.msg--user')[1].querySelector('[data-action=\"copy-message\"]').innerText.includes('Copied')", timeout=3000)
            clip = read_clipboard_text()
            check(clip == "Расскажи о космосе", f"Copy on a user bubble did not reach the Windows clipboard: {clip!r}")
            note("Copy on a user bubble put 'Расскажи о космосе' on the Windows clipboard")

            first_user.locator('[data-action="edit-message"]').click()
            page.wait_for_selector("#composerEditing:not([hidden])")
            check(page.locator("#composerInput").input_value() == "What time is it?", "Edit did not load the user message into the composer")
            check(page.locator(".msg--user.is-editing").count() == 1, "the edited user bubble is not highlighted")
            check(page.locator("#sendBtn").get_attribute("aria-label") == "Save and send", "the send button should read Save and send while editing")
            page.locator("#composerInput").fill("What time is it now?")
            page.locator("#composerInput").press("Enter")
            wait_until(page, "document.querySelectorAll('.msg--assistant:not(.is-streaming)').length === 1", timeout=15000)
            wait_until(page, "document.querySelector('#composerEditing').hidden === true", timeout=4000)
            kept_users = page.locator(".msg--user .bubble-text").all_inner_texts()
            check(kept_users == ["What time is it now?"], f"editing the first user message should replace it and the later turn: {kept_users}")
            edited_reply = page.locator(".msg--assistant:not(.is-streaming) .bubble-text").last.inner_text()
            check(edited_reply.startswith("It's "), f"reply to the edited message unexpected: {edited_reply!r}")
            listed = page.evaluate("() => window.__TAURI__.core.invoke('qwark_api', { method: 'GET', path: '/api/conversations', body: null })")
            conv = [c for c in listed["data"]["conversations"] if str(c["title"]).startswith("What time is it")]
            check(len(conv) == 1, f"edited conversation missing from history: {listed}")
            stored = page.evaluate("(id) => window.__TAURI__.core.invoke('qwark_api', { method: 'GET', path: `/api/conversations/${id}/messages`, body: null })", conv[0]["id"])
            persisted = [(m["role"], m["content"]) for m in stored["data"]["messages"]]
            check(len(persisted) == 2 and persisted[0] == ("user", "What time is it now?") and persisted[1][0] == "assistant", f"edited branch was not persisted: {persisted}")
            note("Edit on the first user bubble rewrote it as 'What time is it now?' through qwark_stream_chat editMessageId; the old later turn was replaced in the flyout and in SQLite")

            page.locator('[data-action="new-chat"]').click()
            page.wait_for_selector(".chat-empty")
            before = assistant_count(page)
            page.locator("#composerInput").fill("Расскажи длинный ответ")
            page.locator("#composerInput").press("Enter")
            page.wait_for_selector(".msg.is-streaming.has-text .bubble-text", timeout=8000)
            wait_until(page, "document.querySelector('.msg.is-streaming.has-text .bubble-text').innerText.length > 0", timeout=6000)
            page.locator("#sendBtn").click()
            wait_until(page, "document.querySelector('#sendBtn.is-stop') === null", timeout=6000)
            page.wait_for_timeout(250)
            check(page.locator(".msg--assistant.is-stopped").count() == 1, "stopped bubble missing after Stop in native window")
            partial = page.locator(".msg--assistant.is-stopped .bubble-text").inner_text()
            check("часть" in partial, f"partial answer should be kept after Stop: {partial!r}")
            page.wait_for_timeout(700)
            check(page.locator(".msg--assistant.is-stopped .bubble-text").inner_text() == partial, "stream continued after Stop in native window")
            check(assistant_count(page) == before + 1, "stopped reply should be persisted once")
            note("Stop cancelled the native stream and persisted the partial reply (qwark_stop_chat)")

            # Replay at the default volume 0 stays silent and explains how to enable sound.
            page.locator('[data-action="new-chat"]').click()
            page.wait_for_selector(".chat-empty")
            reply = send(page, "What time is it?", timeout=15000)
            check(reply.startswith("It's "), f"second time reply unexpected: {reply!r}")
            page.locator(".msg--assistant").last.locator('[data-action="replay"]').click()
            page.wait_for_selector(".toast--info", timeout=4000)
            check("Voice volume is at 0" in page.locator(".toast--info").last.inner_text(), "replay at volume 0 should explain the silent default")
            wait_toasts_gone(page, 7000)
            note("Replay at the default volume 0 stayed silent and showed the volume hint")

            # ---- resting state + due reminder: notice bubble above the tray icon ----
            page.locator('.panel [data-action="close-panel"]').click()
            wait_hidden(page, timeout=6000)
            now = datetime.now(timezone.utc)
            due = (now - timedelta(seconds=1)).strftime("%Y-%m-%dT%H:%M:%S.000Z")
            stamp = now.strftime("%Y-%m-%dT%H:%M:%S.000Z")
            conn = sqlite3.connect(str(data_dir / "qwark.db"), timeout=8)
            try:
                conn.execute(
                    "INSERT INTO schedules(id, kind, label, due_at, recurrence, enabled, fired_at, created_at) VALUES(?,?,?,?,?,?,?,?)",
                    ("smoke-reminder", "reminder", "Smoke reminder", due, "once", 1, None, stamp),
                )
                conn.commit()
            finally:
                conn.close()
            notice_state = wait_mode(page, "notice", timeout=10000)
            page.wait_for_timeout(400)
            native = shell_state(page)
            check(native["visible"] is True, "notice bubble should be visible")
            check(native.get("in_taskbar") is False, "a notice bubble must not be listed on the taskbar or in Alt+Tab")
            check(abs(native["width"] - 420) <= 2 and abs(native["height"] - 116) <= 2, f"notice bubble size unexpected: {native}")
            bottom = native["y"] + native["height"]
            check(abs(bottom - (work_bottom - 6)) <= 8, f"notice bubble should sit just above the taskbar: bottom={bottom}, taskbar top={work_bottom}")
            page.wait_for_selector(".toast--notification", timeout=6000)
            toast_text = page.locator(".toast--notification").last.inner_text()
            check("Smoke reminder" in toast_text and "Reminder" in toast_text, f"notification toast text unexpected: {toast_text!r}")
            notice_shape = page.evaluate("""() => {
              const t = document.querySelector('.toast--notification');
              const b = t.getBoundingClientRect();
              const a = getComputedStyle(t, '::after');
              return {
                x: b.x, y: b.y, w: b.width, h: b.height, shadow: getComputedStyle(t).boxShadow,
                tailDisplay: a.display, tailLeft: parseFloat(a.left),
                tailX: parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--tail-x')),
              };
            }""")
            check(notice_shape["shadow"] == "none", f"the notice toast must not paint a clipped shadow: {notice_shape}")
            check(notice_shape["tailDisplay"] != "none", "the notice tail is hidden")
            check(abs(notice_shape["x"] - 8) <= 1 and abs(notice_shape["y"] - 8) <= 1 and abs(notice_shape["w"] - 404) <= 2 and abs(notice_shape["h"] - 86) <= 2, f"notice toast should fill the bubble window: {notice_shape}")
            check(abs(notice_shape["tailLeft"] - (notice_shape["tailX"] - 14)) <= 2, f"notice tail should be centred on the tray icon: {notice_shape}")
            note("notice bubble is not on the taskbar / Alt+Tab, has no clipped shadow and its tail points at the tray icon")
            shot(page, screens, "S16-native-notice.png")
            page.locator(".toast--notification .toast-dismiss").click()
            wait_hidden(page, timeout=6000)
            check(page.locator(".toast--notification").count() == 0, "notification toast should be dismissed")
            note(f"a due reminder opened a {native['width']:.0f}x{native['height']:.0f} notice bubble above the tray icon (qwark:notification) and hid again after dismiss")

            # ---- second launch wakes the running instance instead of starting twice ----
            watch_panel_enter(page)
            page.evaluate("() => { window.__panelEnterSeen = false; }")
            second = subprocess.Popen([str(exe)], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            try:
                code = second.wait(timeout=8)
            except subprocess.TimeoutExpired:
                second.kill()
                raise AssertionError("second Qwark launch did not exit")
            check(code == 0, f"second launch exited with {code}")
            state = wait_mode(page, "panel", timeout=6000)
            page.wait_for_selector(".panel")
            native = shell_state(page)
            check(native["visible"] is True, "second launch did not show the panel of the running instance")
            check(native.get("in_taskbar") is True, "the woke panel should be on the taskbar and in Alt+Tab")
            wait_until(page, "window.__panelEnterSeen === true", timeout=3000)
            page.wait_for_timeout(350)
            check(page.evaluate("document.documentElement.dataset.panelEnter || ''") == "", "the entrance attribute should clear after the animation window")
            page.locator('.panel [data-action="close-panel"]').click()
            wait_hidden(page, timeout=6000)
            note("a second launch exited immediately and woke the running instance: the panel opened with the pointer-driven entrance motion from the tray icon")

            # ---- no listening ports, clean console ----
            ports = listening_tcp_ports(proc.pid)
            check(not ports, f"Qwark.exe is listening on ports: {ports}")
            note("netstat confirms the Qwark.exe process opens no TCP listening ports")
            hard_errors = [entry for entry in logs if entry.startswith("pageerror") or "Failed to load resource" in entry]
            check(not hard_errors, f"native window logged errors: {hard_errors}")
            if logs:
                note(f"other browser-console entries (informational): {logs[:5]}")

            # ---- Quit from Settings -> About -> Quit Qwark ----
            hotkey_until_mode(page, "panel")
            page.wait_for_selector(".panel")
            page.locator('.panel [data-action="open-settings"]').click()
            page.wait_for_selector("#settingsHeading")
            wait_mode(page, "settings", timeout=8000)
            page.locator('[data-action="settings-section"][data-section="about"]').click()
            page.wait_for_selector(".about-card")
            page.wait_for_timeout(400)
            page.locator('.data-card--danger [data-action="win-quit"]').click()
            try:
                code = proc.wait(timeout=8)
            except subprocess.TimeoutExpired:
                raise AssertionError("Quit Qwark did not close the process")
            check(code == 0, f"Quit Qwark exited with code {code}")
            note("Quit Qwark from About closed the process cleanly")
            browser.close()

        app_log = (temp_root / "qwark-native.log").read_text(encoding="utf-8", errors="replace")
        check("tray icon could not be created" not in app_log, "tray icon setup reported an error in the app log")
        note("tray icon and hotkey setup reported no warnings in the app log")

        # ---- fresh database on a simulated Russian Windows: auto system language ----
        cdp_ru = free_port()
        ru_data = temp_root / "ru-data"
        env_ru = build_env(ru_data, mock_url, cdp_ru, "ru")
        ru_log = open(temp_root / "qwark-native-ru.log", "wb")
        ru_proc = subprocess.Popen([str(exe)], env=env_ru, stdout=ru_log, stderr=subprocess.STDOUT)
        try:
            wait_for_target(cdp_ru, ru_proc)
            with sync_playwright() as p:
                browser = p.chromium.connect_over_cdp(f"http://127.0.0.1:{cdp_ru}")
                ctx = browser.contexts[0]
                page = ctx.pages[0] if ctx.pages else ctx.wait_for_event("page")
                page.wait_for_selector("#onboardingForm", timeout=20000)
                wait_until(page, "document.documentElement.lang === 'ru'", timeout=6000)
                check("Кварк" in page.title(), f"Russian system should open onboarding in Russian: {page.title()!r}")
                ru_boot = page.evaluate("() => window.__TAURI__.core.invoke('qwark_api', { method: 'GET', path: '/api/bootstrap', body: null })")
                ru_settings = ru_boot["data"]["settings"]
                check(ru_settings["ui.interface_language"] == "ru", f"fresh DB on ru system should adopt Russian: {ru_settings['ui.interface_language']}")
                check(ru_settings["speech.voice_language"] == "ru" and ru_settings["speech.voice"] == "ru-dmitri", "voice should follow the system language (ru-dmitri)")
                check(ru_settings["speech.volume"] == 0, "volume default should stay 0")
                check(ru_boot["data"]["info"]["system_language"] == "ru", "system language should be reported as ru")
                page.locator('input[name="onbMode"][value="keys"]').check(force=True)
                page.locator(".onb-next").click()
                page.wait_for_selector('.onb-step[data-step="2"]')
                check(page.locator('input[name="onbLang"]:checked').get_attribute("value") == "ru", "Russian should be preselected on a Russian system")
                shot(page, screens, "S16-native-auto-language-ru.png")
                note("fresh database on a Russian system opened onboarding in Russian automatically (language + voice ru-dmitri)")
                page.locator('.desk-titlebar [data-action="win-quit"]').click()
                try:
                    code = ru_proc.wait(timeout=8)
                except subprocess.TimeoutExpired:
                    raise AssertionError("onboarding close button did not close the second launch")
                check(code == 0, f"onboarding close exited with {code}")
                browser.close()
        finally:
            try:
                if ru_proc.poll() is None:
                    ru_proc.terminate()
                    ru_proc.wait(timeout=5)
            except Exception:
                pass
            ru_log.close()

        ok = True
        note("ALL NATIVE SMOKE CHECKS PASSED")
        return 0
    except Exception as error:  # noqa: BLE001
        note(f"NATIVE SMOKE FAILED: {error}")
        return 1
    finally:
        if autostart_touched:
            try:
                current = read_run_value()
                if current is not None and current.lower() == expected_value.lower():
                    delete_run_value()
                    note("cleanup removed the test autostart value")
            except Exception as cleanup_error:  # noqa: BLE001
                note(f"autostart cleanup failed: {cleanup_error}")
        try:
            if proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(timeout=6)
                except subprocess.TimeoutExpired:
                    proc.kill()
        except Exception:
            pass
        log_file.close()
        try:
            mock_server.shutdown()
            mock_server.server_close()
        except Exception:
            pass
        app_log = (temp_root / "qwark-native.log").read_text(encoding="utf-8", errors="replace")
        if not ok and app_log.strip():
            note("---- qwark-native.log (tail) ----")
            for line in app_log.splitlines()[-12:]:
                note(line)
        tracing_log = data_dir / "qwark.log"
        if not ok and tracing_log.exists():
            note("---- qwark.log (tail) ----")
            for line in tracing_log.read_text(encoding="utf-8", errors="replace").splitlines()[-12:]:
                note(line)
        try:
            Path(args.report).write_text("\n".join(REPORT) + "\n", encoding="utf-8")
        except Exception:
            pass
        if os.environ.get("QWARK_SMOKE_KEEP") != "1":
            shutil.rmtree(temp_root, ignore_errors=True)
        else:
            log(f"kept temporary directory: {temp_root}")


if __name__ == "__main__":
    sys.exit(main())
