#!/usr/bin/env python3
"""End-to-end browser test + screenshot capture for the Qwark Rust rebuild.

Starts a local mock OpenAI/GitHub/Open-Meteo server, launches the Qwark loopback
test harness (`qwark-web`, which serves the same embedded UI and API as the
desktop exe) against a throw-away data directory and drives the UI with Playwright.

    python replica/scripts/e2e.py --binary target/debug/qwark-web.exe

Screenshots land in replica/clone-screens/. The temporary Qwark data directory is
removed afterwards. Requires: playwright + Google Chrome (channel="chrome").
"""
from __future__ import annotations

import argparse
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
import urllib.parse
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[2]


def fake_key(*parts: str) -> str:
    """Assemble key-shaped test fixtures at runtime.

    The repository never contains a literal that looks like a real credential,
    so secret scanners have nothing to flag.
    """
    return "".join(parts)


VALID_GROQ_KEY = fake_key("gsk", "_e2e_", "valid_key_", "1234567890")
BAD_GROQ_KEY = fake_key("gsk", "_bad_", "key_", "12345678")
GITHUB_TOKEN = fake_key("ghp", "_e2e_", "token_", "1234567890")
LONG_ANSWER = "Космос огромен, и его свет летит к нам миллионы лет."


def log(message: str) -> None:
    print(f"[e2e] {message}", flush=True)


def check(condition: bool, message: str) -> None:
    if not condition:
        raise AssertionError(message)


def free_port() -> int:
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return int(sock.getsockname()[1])


# --------------------------------------------------------------------- mock server


class MockState:
    def __init__(self) -> None:
        self.lock = threading.Lock()
        self.llm_requests: list[dict] = []
        self.created_issues: list[dict] = []


class MockHandler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.0"

    def log_message(self, fmt, *args):  # noqa: A003 - silence the mock server
        return

    @property
    def mock(self) -> MockState:
        return self.server.mock  # type: ignore[attr-defined]

    def _body(self) -> dict:
        length = int(self.headers.get("Content-Length") or "0")
        if not length:
            return {}
        try:
            return json.loads(self.rfile.read(length).decode("utf-8"))
        except Exception:
            return {}

    def _json(self, status: int, payload) -> None:
        raw = json.dumps(payload, ensure_ascii=False).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    def _bearer(self) -> str:
        value = self.headers.get("Authorization") or ""
        return value.removeprefix("Bearer ").strip()

    def _valid_groq(self) -> bool:
        return self._bearer() == VALID_GROQ_KEY

    def do_GET(self):  # noqa: N802
        parsed = urllib.parse.urlparse(self.path)
        path = parsed.path
        if path == "/local/models":
            return self._json(200, {"data": [{"id": "mock-local"}]})
        if path == "/geo/search":
            q = urllib.parse.parse_qs(parsed.query).get("name", ["Moscow"])[0]
            name = "Лондон" if "lond" in q.lower() else "Москва"
            return self._json(200, {"results": [{"name": name, "latitude": 55.75, "longitude": 37.62, "country": "Россия" if name == "Москва" else "Великобритания"}]})
        if path == "/forecast":
            return self._json(200, {
                "current": {"temperature_2m": -7.2, "apparent_temperature": -11.4, "relative_humidity_2m": 83.0, "wind_speed_10m": 4.1, "weather_code": 3},
                "daily": {"temperature_2m_max": [-5.0], "temperature_2m_min": [-9.2]},
            })
        if path.startswith("/github/"):
            if self._bearer() != GITHUB_TOKEN:
                return self._json(401, {"message": "Bad credentials"})
            sub = path[len("/github"):]
            if sub == "/user":
                return self._json(200, {"login": "octo"})
            if sub == "/user/repos":
                return self._json(200, [{"full_name": "octo/hello", "description": "Demo repo", "stargazers_count": 7, "html_url": "https://github.com/octo/hello"}])
            if sub == "/issues" or sub.startswith("/search/"):
                return self._json(200, [] if sub == "/issues" else {"items": []})
            if sub == "/notifications":
                return self._json(200, [])
            return self._json(404, {"message": "Not Found"})
        return self._json(404, {"error": "not found"})

    def do_POST(self):  # noqa: N802
        parsed = urllib.parse.urlparse(self.path)
        path = parsed.path
        body = self._body()
        if path == "/groq/chat/completions":
            self._groq(body)
            return
        if path == "/local/chat/completions":
            self._sse(["Локальный ответ"])
            return
        if path.startswith("/github/repos/") and path.endswith("/issues"):
            if self._bearer() != GITHUB_TOKEN:
                return self._json(401, {"message": "Bad credentials"})
            parts = path.strip("/").split("/")
            owner, repo = parts[2], parts[3]
            title = body.get("title", "")
            with self.mock.lock:
                self.mock.created_issues.append({"owner": owner, "repo": repo, "title": title})
            return self._json(201, {"number": 1, "title": title, "html_url": f"https://github.com/{owner}/{repo}/issues/1"})
        return self._json(404, {"error": "not found"})

    def _groq(self, body: dict) -> None:
        streaming = bool(body.get("stream"))
        with self.mock.lock:
            self.mock.llm_requests.append({"auth": self._bearer(), "body": body})
        if not self._valid_groq():
            if streaming:
                self._json(401, {"error": {"message": "Invalid API key"}})
            else:
                return self._json(401, {"error": {"message": "Invalid API key"}})
        if not streaming:
            return self._json(200, {"choices": [{"message": {"content": "pong"}}]})
        messages = body.get("messages") or []
        user_text = messages[-1].get("content", "") if messages else ""
        if "длинный" in user_text:
            chunks = [f"часть{i} " for i in range(40)]
            self._sse(chunks, delay=0.11)
        else:
            self._sse(["Космос ", "огромен, ", "и его свет ", "летит к нам ", "миллионы лет."], delay=0.04)

    def _sse(self, chunks: list[str], delay: float = 0.0) -> None:
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream; charset=utf-8")
        self.send_header("Cache-Control", "no-cache")
        self.end_headers()
        try:
            for chunk in chunks:
                payload = json.dumps({"choices": [{"delta": {"content": chunk}}]}, ensure_ascii=False)
                self.wfile.write(f"data: {payload}\n\n".encode("utf-8"))
                self.wfile.flush()
                if delay:
                    time.sleep(delay)
            self.wfile.write(b"data: [DONE]\n\n")
            self.wfile.flush()
        except (BrokenPipeError, ConnectionResetError, ConnectionAbortedError, OSError):
            # The browser pressed Stop or the test server is shutting down.
            pass


def start_mock() -> tuple[ThreadingHTTPServer, str, MockState]:
    mock = MockState()
    server = ThreadingHTTPServer(("127.0.0.1", 0), MockHandler)
    server.mock = mock  # type: ignore[attr-defined]
    port = server.server_address[1]
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server, f"http://127.0.0.1:{port}", mock


# ------------------------------------------------------------------- Qwark process


def api_json(base: str, method: str, path: str, body: dict | None = None):
    data = None if body is None else json.dumps(body).encode("utf-8")
    request = urllib.request.Request(base + path, data=data, method=method, headers={"Content-Type": "application/json"} if data else {})
    with urllib.request.urlopen(request, timeout=10) as response:
        return json.loads(response.read().decode("utf-8"))


class QwarkServer:
    def __init__(self, binary: Path, data_dir: Path, endpoints: str, log_path: Path, extra_env: dict | None = None) -> None:
        self.port = free_port()
        self.base = f"http://127.0.0.1:{self.port}"
        env = os.environ.copy()
        env.update({
            "QWARK_INSECURE_MEMORY_SECRETS": "1",
            "RUST_LOG": "qwark=info",
            # Pin the simulated Windows display language so default-language
            # checks are deterministic on any machine; the auto-language test
            # below overrides it explicitly.
            "QWARK_SYSTEM_LANGUAGE": "en",
            "QWARK_GROQ_BASE_URL": endpoints + "/groq",
            "QWARK_OPENROUTER_BASE_URL": endpoints + "/openrouter",
            "QWARK_OPENAI_BASE_URL": endpoints + "/openai",
            "QWARK_OLLAMA_BASE_URL": endpoints + "/local",
            "QWARK_GITHUB_API_URL": endpoints + "/github",
            "QWARK_GEO_BASE_URL": endpoints + "/geo",
            "QWARK_FORECAST_BASE_URL": endpoints,
        })
        if extra_env:
            env.update(extra_env)
        self.log_file = open(log_path, "wb")
        creation = getattr(subprocess, "CREATE_NO_WINDOW", 0)
        self.proc = subprocess.Popen(
            [str(binary), "--port", str(self.port), "--no-open", "--data-dir", str(data_dir)],
            env=env, stdout=self.log_file, stderr=subprocess.STDOUT, creationflags=creation,
        )
        deadline = time.time() + 15
        while time.time() < deadline:
            try:
                if api_json(self.base, "GET", "/api/health").get("status") == "ok":
                    return
            except Exception:
                time.sleep(0.15)
        raise RuntimeError(f"Qwark did not become healthy on {self.base}; see {log_path}")

    def stop(self) -> None:
        if self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.proc.kill()
        self.log_file.close()


# --------------------------------------------------------------------- UI helpers


def collect_logs(page) -> list[str]:
    logs: list[str] = []
    page.on("console", lambda msg: logs.append(f"console.{msg.type}: {msg.text}") if msg.type in ("error", "warning") else None)
    page.on("pageerror", lambda error: logs.append(f"pageerror: {error}"))
    return logs


def assert_clean(logs: list[str], label: str) -> None:
    check(not logs, f"{label}: browser console errors/warnings: {logs}")


def no_horizontal_overflow(page) -> bool:
    return bool(page.evaluate("document.documentElement.scrollWidth <= window.innerWidth + 1"))


def wait_until(page, expression: str, timeout: int = 8000, arg=None) -> None:
    """Poll with page.evaluate instead of wait_for_function.

    Playwright's wait_for_function compiles its predicate as a script string inside
    the page, which a strict Content-Security-Policy (ours, or one injected by a
    security suite) rightly blocks. page.evaluate goes through the debugger
    protocol instead.
    """
    deadline = time.time() + timeout / 1000.0
    last_error = None
    while time.time() < deadline:
        try:
            result = page.evaluate(expression, arg) if arg is not None else page.evaluate(expression)
            if result:
                return
        except Exception as exc:  # page may be between renders/navigations
            last_error = exc
        page.wait_for_timeout(80)
    raise AssertionError(f"wait_until timed out after {timeout} ms: {expression} (last error: {last_error})")


def assistant_count(page) -> int:
    return int(page.locator(".msg--assistant:not(.is-streaming)").count())


def wait_for_reply(page, before: int, timeout: int = 15000) -> str:
    wait_until(
        page,
        "(n) => document.querySelectorAll('.msg--assistant:not(.is-streaming)').length >= n",
        arg=before + 1, timeout=timeout,
    )
    page.wait_for_timeout(220)
    return page.locator(".msg--assistant:not(.is-streaming) .bubble-text").last.inner_text()


def send(page, text: str, timeout: int = 15000) -> str:
    before = assistant_count(page)
    page.locator("#composerInput").fill(text)
    page.locator("#composerInput").press("Enter")
    return wait_for_reply(page, before, timeout)


def open_section(page, section: str) -> None:
    page.locator(f'[data-action="settings-section"][data-section="{section}"]').click()
    page.wait_for_timeout(450)


def wait_toasts_gone(page, timeout: int = 8000) -> None:
    try:
        wait_until(page, "document.querySelectorAll('.toast').length === 0", timeout=timeout)
    except Exception:
        # Some toasts (notifications) are dismissed explicitly elsewhere.
        pass


def dismiss_error_toasts(page) -> None:
    for _ in range(page.locator(".toast .toast-dismiss").count()):
        page.locator(".toast .toast-dismiss").first.click()
        page.wait_for_timeout(120)


def screenshot(page, screens: Path, name: str) -> None:
    path = screens / name
    page.screenshot(path=str(path))
    log(f"screenshot {name}")


# --------------------------------------------------------------------------- flow


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", default=str(ROOT / "target" / "debug" / "qwark-web.exe"))
    parser.add_argument("--screens", default=str(ROOT / "replica" / "clone-screens"))
    parser.add_argument("--headed", action="store_true")
    args = parser.parse_args()
    binary = Path(args.binary).resolve()
    screens = Path(args.screens).resolve()
    screens.mkdir(parents=True, exist_ok=True)
    check(binary.exists(), f"Qwark binary not found: {binary}. Run `cargo build` first.")

    temp_root = Path(tempfile.mkdtemp(prefix="qwark-e2e-"))
    mock_server, mock_url, mock = start_mock()
    servers: list[QwarkServer] = []
    browser = None
    try:
        main_data = temp_root / "main-data"
        mobile_onb_data = temp_root / "mobile-onboarding-data"
        main_server = QwarkServer(binary, main_data, mock_url, temp_root / "qwark-main.log")
        servers.append(main_server)
        BASE = main_server.base
        log(f"main Qwark server on {BASE} (mock upstream {mock_url})")

        with sync_playwright() as p:
            browser = p.chromium.launch(channel="chrome", headless=not args.headed)

            # ============================================================
            # Desktop / dark / Russian — full product walkthrough
            # ============================================================
            ctx = browser.new_context(viewport={"width": 1440, "height": 900}, color_scheme="dark")
            ctx.grant_permissions(["clipboard-read", "clipboard-write"], origin=BASE)
            page = ctx.new_page()
            logs = collect_logs(page)
            page.goto(BASE + "/", wait_until="networkidle")
            page.wait_for_selector("#onboardingForm")
            # English is the default language for a fresh install.
            check("Qwark" in page.title() and "Hi, I'm Qwark" in page.title(), f"onboarding title should be English by default: {page.title()!r}")
            check(page.evaluate("document.documentElement.lang") == "en", "default interface language is not English")
            check("How shall we begin?" in page.locator("#onbStepTitle").inner_text(), "onboarding step 1 should be in English")
            screenshot(page, screens, "S01.png")

            # Choose "with my own key"; the mocked stream later runs once a key is saved.
            page.locator('input[name="onbMode"][value="keys"]').check(force=True)
            check(page.locator('input[name="onbMode"][value="keys"]').is_checked(), "mode radio not selected")

            # Step 2: 16 languages, English preselected; take the English grid screenshot,
            # then switch the walkthrough to Russian.
            page.locator(".onb-next").click()
            page.wait_for_selector('.onb-step[data-step="2"]')
            check(page.locator('input[name="onbLang"]').count() == 16, "expected sixteen onboarding languages")
            check(page.locator('input[name="onbLang"]:checked').get_attribute("value") == "en", "English should be preselected")
            # The language grid scrolls; scroll the selected English option into view.
            page.locator('label.lang-option:has(input[value="en"])').scroll_into_view_if_needed()
            page.wait_for_timeout(200)
            screenshot(page, screens, "S01-step2.png")
            page.locator('input[name="onbLang"][value="ru"]').check(force=True)
            wait_until(page, "document.documentElement.lang === 'ru'", timeout=4000)
            page.wait_for_timeout(250)
            page.locator("#onbName").fill("Иван")
            page.locator(".onb-next").click()
            page.wait_for_selector('.onb-step[data-step="3"]')
            check("Как ко мне обращаться" in page.locator("#onbStepTitle").inner_text(), "step 3 title missing")
            screenshot(page, screens, "S01-step3.png")
            page.locator('input[name="onbAddress"][value="name"]').check(force=True)
            check(page.locator('input[name="onbAddress"][value="name"]').is_checked(), "address radio not selected")
            page.locator(".onb-next").click()
            page.wait_for_selector(".mascot-dock")
            page.wait_for_selector(".panel", state="detached")
            check(api_json(BASE, "GET", "/api/bootstrap")["onboarding_done"] is True, "onboarding not persisted")
            log("onboarding completed")
            wait_toasts_gone(page, 9000)
            screenshot(page, screens, "S02.png")

            # Hotkey opens the panel; Escape closes it; hotkey opens it again.
            page.keyboard.press("Control+Alt+q")
            page.wait_for_selector(".panel")
            page.wait_for_timeout(350)
            check(page.evaluate("document.activeElement && document.activeElement.id") == "composerInput", "composer not focused after hotkey")
            page.keyboard.press("Escape")
            page.wait_for_selector(".panel", state="detached")
            page.keyboard.press("Control+Alt+q")
            page.wait_for_selector(".panel")
            page.wait_for_timeout(450)
            screenshot(page, screens, "S03-empty.png")
            log("hotkey open/close works")

            # Open settings from the panel toolbar.
            page.locator('.panel [data-action="open-settings"]').click()
            page.wait_for_selector("#settingsHeading")
            check(page.locator("#settingsHeading").inner_text() == "Общение", "settings did not open on Conversation")

            # ---- Conversation: edit name + address saved through the API.
            name_input = page.locator('[data-setting-key="persona.user_name"]')
            name_input.fill("Иван Петрович")
            name_input.press("Tab")
            page.wait_for_timeout(350)
            check(api_json(BASE, "GET", "/api/bootstrap")["settings"]["persona.user_name"] == "Иван Петрович", "persona name not saved")
            page.locator('[data-setting-key="persona.address"]').select_option("ty")
            page.wait_for_timeout(450)
            check(api_json(BASE, "GET", "/api/bootstrap")["settings"]["persona.address"] == "ty", "address not saved")
            page.locator('[data-setting-key="persona.address"]').select_option("name")
            page.wait_for_timeout(450)
            screenshot(page, screens, "S05-communication.png")

            # ---- Appearance: theme, text size, power saving, collapse timer, language switch.
            open_section(page, "appearance")
            page.locator('[data-setting-key="ui.theme"]').select_option("light")
            page.wait_for_timeout(300)
            check(page.evaluate("document.documentElement.dataset.theme") == "light", "light theme not applied")
            page.locator('[data-setting-key="ui.theme"]').select_option("system")
            page.wait_for_timeout(250)
            page.locator('[data-setting-key="ui.text_size"]').select_option("large")
            page.wait_for_timeout(300)
            check(page.evaluate("getComputedStyle(document.documentElement).getPropertyValue('--text-scale').trim()") == "1.1", "text scale not applied")
            page.locator('[data-setting-key="ui.text_size"]').select_option("medium")
            page.wait_for_timeout(300)
            power_switch = page.locator('[data-action="toggle-setting"][data-key="ui.power_save"]')
            power_switch.click()
            page.wait_for_timeout(300)
            check(power_switch.get_attribute("aria-checked") == "true" and page.evaluate("document.body.classList.contains('reduce-motion')"), "power saving not applied")
            power_switch.click()
            page.wait_for_timeout(300)
            page.locator('[data-setting-key="ui.collapse_timer"]').select_option("15")
            page.wait_for_timeout(400)
            check(api_json(BASE, "GET", "/api/bootstrap")["settings"]["ui.collapse_timer"] == 15, "collapse timer not saved")
            page.locator('[data-setting-key="ui.collapse_timer"]').select_option("0")
            page.wait_for_timeout(400)
            # Language switch: every one of the 16 locales is complete, English and Russian
            # are screenshotted, and the rest are checked live (lang attribute + translated heading).
            page.locator('[data-setting-key="ui.interface_language"]').select_option("en")
            wait_until(page, "document.querySelector('#settingsHeading') && document.querySelector('#settingsHeading').innerText === 'Appearance'", timeout=5000)
            check("Conversation" in page.locator(".settings-nav").inner_text(), "English nav missing")
            screenshot(page, screens, "S06-appearance-en.png")
            other_langs = ["es", "pt", "fr", "de", "it", "zh", "ja", "ko", "tr", "pl", "uk", "nl", "vi", "id"]
            for code in other_langs:
                page.locator('[data-setting-key="ui.interface_language"]').select_option(code)
                try:
                    wait_until(
                        page,
                        "(c) => document.documentElement.lang === c && document.querySelector('#settingsHeading') && document.querySelector('#settingsHeading').innerText.trim().length > 0 && document.querySelector('#settingsHeading').innerText !== 'sec.appearance' && document.querySelector('#settingsHeading').innerText !== 'Appearance'",
                        timeout=5000,
                        arg=code,
                    )
                except AssertionError as exc:
                    info = page.evaluate("({lang: document.documentElement.lang, heading: document.querySelector('#settingsHeading') ? document.querySelector('#settingsHeading').innerText : null, selected: document.querySelector('[data-setting-key=\"ui.interface_language\"]') ? document.querySelector('[data-setting-key=\"ui.interface_language\"]').value : null})")
                    raise AssertionError(f"language switch to {code} failed: {info}") from exc
            settings_now = api_json(BASE, "GET", "/api/bootstrap")["settings"]
            check(settings_now["ui.interface_language"] == "id", "last checked language not saved")
            page.locator('[data-setting-key="ui.interface_language"]').select_option("ru")
            wait_until(page, "document.querySelector('#settingsHeading') && document.querySelector('#settingsHeading').innerText === 'Внешний вид'", timeout=5000)
            page.wait_for_timeout(300)
            screenshot(page, screens, "S06-appearance.png")
            log("appearance controls and all 16 languages verified")

            # ---- Speech: volume defaults to 0, voice language + voice follow each other.
            open_section(page, "speech")
            check(page.locator('[data-setting-key="speech.volume"]').input_value() == "0", "speech volume should default to 0")
            check(api_json(BASE, "GET", "/api/bootstrap")["settings"]["speech.volume"] == 0, "default speech volume is not 0")
            check(page.locator('[data-setting-key="speech.voice"]').input_value() == "ru-dmitri", "Russian onboarding should pick ru-dmitri")
            page.locator('[data-setting-key="speech.voice_language"]').select_option("ja")
            page.wait_for_timeout(600)
            check(page.locator('[data-setting-key="speech.voice"]').input_value() == "ja-captain", "voice did not follow language to ja-captain")
            page.locator('[data-setting-key="speech.voice_language"]').select_option("ru")
            page.wait_for_timeout(600)
            check(page.locator('[data-setting-key="speech.voice"]').input_value() == "ru-dmitri", "voice did not return to ru-dmitri")
            page.locator('[data-setting-key="speech.voice"]').select_option("ru-irina")
            page.wait_for_timeout(600)
            settings_now = api_json(BASE, "GET", "/api/bootstrap")["settings"]
            check(settings_now["speech.voice"] == "ru-irina" and settings_now["speech.voice_language"] == "ru", "voice choice not saved")
            # Volume slider: raise to 50, confirm persistence, then back to 0 for the silent default.
            slider = page.locator('[data-setting-key="speech.volume"]')
            slider.evaluate("(el) => { el.value = '50'; el.dispatchEvent(new Event('input', { bubbles: true })); el.dispatchEvent(new Event('change', { bubbles: true })); }")
            wait_until(page, "() => document.getElementById('out-speech.volume') && document.getElementById('out-speech.volume').textContent === '50%'", timeout=3000)
            page.wait_for_timeout(500)
            check(api_json(BASE, "GET", "/api/bootstrap")["settings"]["speech.volume"] == 50, "volume change not saved")
            slider.evaluate("(el) => { el.value = '0'; el.dispatchEvent(new Event('input', { bubbles: true })); el.dispatchEvent(new Event('change', { bubbles: true })); }")
            page.wait_for_timeout(500)
            check(api_json(BASE, "GET", "/api/bootstrap")["settings"]["speech.volume"] == 0, "volume did not return to 0")
            page.locator(".settings-content").evaluate("el => el.scrollTo(0, 0)")
            screenshot(page, screens, "S07-speech.png")
            log("speech settings verified")

            # ---- Neural TTS endpoint + voices section (16 languages, 20 Piper voices, preview on click).
            tts_req = urllib.request.Request(
                BASE + "/api/tts",
                data=json.dumps({"text": "Hello! This is Qwark.", "voice": "en-ryan"}).encode("utf-8"),
                method="POST",
                headers={"Content-Type": "application/json"},
            )
            with urllib.request.urlopen(tts_req, timeout=60) as resp:
                wav = resp.read()
                check(resp.headers.get("Content-Type", "").startswith("audio/wav"), f"unexpected TTS content type: {resp.headers.get('Content-Type')}")
            check(wav[:4] == b"RIFF" and wav[8:12] == b"WAVE" and len(wav) > 20000, f"TTS did not return WAV audio ({len(wav)} bytes)")
            data_len = int.from_bytes(wav[40:44], "little")
            check(data_len == len(wav) - 44, "WAV data length mismatch")
            log(f"neural TTS endpoint verified ({len(wav)} bytes of WAV from Piper)")

            open_section(page, "voices")
            page.wait_for_selector(".voice-option")
            check(page.locator(".voice-group").count() == 16, "expected sixteen voice groups")
            check(page.locator(".voice-option").count() == 20, "expected twenty neural voices")
            screenshot(page, screens, "S14-voices.png")
            tts_events = []

            def on_tts_response(response):
                if response.url.endswith("/api/tts"):
                    tts_events.append((response.status, response.headers.get("content-type", "")))

            page.on("response", on_tts_response)
            page.locator('[data-action="voice-select"][data-voice="en-amy"]').click()
            wait_until(page, "document.querySelector('[data-action=\"voice-select\"][data-voice=\"en-amy\"]').getAttribute('aria-pressed') === 'true'", timeout=5000)
            check("Amy" in page.locator(".voice-current").inner_text(), "voice current label not updated to Amy")
            settings_now = api_json(BASE, "GET", "/api/bootstrap")["settings"]
            check(settings_now["speech.voice"] == "en-amy" and settings_now["speech.voice_language"] == "en", "voice selection not linked to language")
            deadline = time.time() + 20
            while time.time() < deadline and not tts_events:
                page.wait_for_timeout(150)
            check(bool(tts_events), "clicking a voice did not play a neural preview via /api/tts")
            check(tts_events[-1][0] == 200 and "audio/wav" in tts_events[-1][1], f"voice preview response unexpected: {tts_events[-1]}")
            page.locator('[data-action="voice-select"][data-voice="ru-dmitri"]').click()
            wait_until(page, "document.querySelector('[data-action=\"voice-select\"][data-voice=\"ru-dmitri\"]').getAttribute('aria-pressed') === 'true'", timeout=5000)
            page.wait_for_timeout(600)
            check("Dmitri" in page.locator(".voice-current").inner_text(), "Dmitri not restored")
            settings_now = api_json(BASE, "GET", "/api/bootstrap")["settings"]
            check(settings_now["speech.voice"] == "ru-dmitri" and settings_now["speech.voice_language"] == "ru", "Russian voice not restored")
            page.remove_listener("response", on_tts_response)
            log("voices section verified (real neural previews)")

            # ---- Models & keys: one pasted key, masked, tested, removed; no provider names.
            open_section(page, "models")
            page.wait_for_selector('.key-card[data-key-card="api"]')
            check("Не сохранён" in page.locator('.key-card[data-key-card="api"]').inner_text(), "key card should start empty")
            page.wait_for_selector('.key-card[data-key-card="local"]')
            models_text = page.locator("#settingsContent").inner_text()
            for provider in ("Groq", "OpenRouter", "Ollama", "OpenAI"):
                check(provider not in models_text, f"provider name leaked into models settings: {provider}")
            check(page.locator('#settingsContent [data-provider]').count() == 0, "old provider cards are still rendered")
            screenshot(page, screens, "S08-models.png")
            page.locator("#key-input-key").fill("abc")
            page.locator('[data-action="key-save"]').click()
            page.wait_for_timeout(500)
            check(page.locator(".toast--error").count() >= 1, "short key should raise an error toast")
            dismiss_error_toasts(page)
            # Unrecognised format is rejected without naming any service.
            page.locator("#key-input-key").fill("plain-text-without-known-prefix")
            page.locator('[data-action="key-save"]').click()
            page.wait_for_timeout(500)
            check(page.locator(".toast--error").count() >= 1, "unknown key format should raise an error toast")
            check("Ключ выглядит неполным" in page.locator(".toast--error").last.inner_text(), "unrecognised key toast copy missing")
            check("Groq" not in page.locator("body").inner_text() and "OpenRouter" not in page.locator("body").inner_text(), "raw backend error leaked provider name")
            dismiss_error_toasts(page)
            check(api_json(BASE, "GET", "/api/secrets")["configured"] is False, "rejected keys must not be stored")
            # A well-formed key is stored, shown only as a mask, and passes/fails the generic test.
            page.locator("#key-input-key").fill(BAD_GROQ_KEY)
            page.locator('[data-action="key-save"]').click()
            wait_until(page, "document.querySelector('.key-card[data-key-card=\"api\"] .key-mask') !== null", timeout=5000)
            check(BAD_GROQ_KEY not in page.locator("body").inner_text(), "raw key leaked into page")
            check(page.locator("#key-input-key").input_value() == "", "key input not cleared after save")
            wait_toasts_gone(page, 5000)
            page.locator('[data-action="key-test"][data-resource="key"]').click()
            page.wait_for_selector("#key-result-key .pill--error", timeout=6000)
            failed_text = page.locator("#key-result-key").inner_text()
            check("Ключ не прошёл проверку" in failed_text, "bad key test should show the generic failure copy")
            check("401" not in failed_text and "Groq" not in failed_text, "bad key test exposed provider details")
            page.locator('[data-action="key-remove"]').click()
            page.wait_for_selector(".modal-card")
            check(page.locator(".modal-card").get_attribute("role") == "alertdialog", "delete key modal is not an alertdialog")
            check("Удалить сохранённый ключ" in page.locator("#modalTitle").inner_text(), "delete modal title missing")
            for provider in ("Groq", "OpenRouter", "Ollama", "OpenAI"):
                check(provider not in page.locator(".modal-card").inner_text(), f"provider name leaked into delete modal: {provider}")
            page.locator('[data-action="modal-confirm"]').click()
            page.wait_for_selector(".modal-card", state="detached")
            page.wait_for_timeout(400)
            overview = api_json(BASE, "GET", "/api/secrets")
            check(overview["configured"] is False and overview["key"] is None, "key was not removed")
            # Save the valid key used by the mocked model.
            page.locator("#key-input-key").fill(VALID_GROQ_KEY)
            page.locator('[data-action="key-save"]').click()
            wait_until(page, "document.querySelector('.key-card[data-key-card=\"api\"] .key-mask') !== null", timeout=5000)
            check(VALID_GROQ_KEY not in page.locator("body").inner_text(), "valid key leaked into page")
            card_text = page.locator('.key-card[data-key-card="api"]').inner_text()
            check("7890" in card_text and "Сохранён" in card_text, "saved key mask/status missing")
            page.locator('[data-action="key-test"][data-resource="key"]').click()
            page.wait_for_selector("#key-result-key .pill--ok", timeout=6000)
            check("Проверка пройдена" in page.locator("#key-result-key").inner_text(), "valid key test did not pass")
            page.locator('[data-action="key-test"][data-resource="local"]').click()
            page.wait_for_selector("#key-result-local .pill--ok", timeout=6000)
            wait_toasts_gone(page, 6000)
            saved_text = page.locator("#settingsContent").inner_text()
            for provider in ("Groq", "OpenRouter", "Ollama", "OpenAI"):
                check(provider not in saved_text, f"provider name leaked into saved models settings: {provider}")
            page.locator(".settings-content").evaluate("el => el.scrollTo(0, 0)")
            screenshot(page, screens, "S08-models-key-saved.png")
            log("models & keys verified")

            # ---- Account: local-only honesty.
            open_section(page, "account")
            body_text = page.locator("#settingsContent").inner_text()
            check("Только это устройство" in body_text and "Облачная синхронизация" in body_text, "account local-only content missing")
            check("device.id" not in body_text, "raw device.id key leaked into account section")
            screenshot(page, screens, "S09-account.png")

            # ---- Integrations: GitHub token/repo/test.
            open_section(page, "integrations")
            page.wait_for_selector(".integration-card #githubToken")
            check("Не подключён" in page.locator(".integration-card").inner_text(), "GitHub should start disconnected")
            page.locator("#githubToken").fill(GITHUB_TOKEN)
            page.locator('[data-action="github-save-token"]').click()
            wait_until(page, "document.querySelector('.integration-card').innerText.includes('Подключён')", timeout=5000)
            check(GITHUB_TOKEN not in page.locator("body").inner_text(), "GitHub token leaked into page")
            check("7890" in page.locator(".integration-card").inner_text(), "GitHub token last4 missing")
            page.locator("#githubRepo").fill("owner/repo")
            page.locator('[data-action="github-save-repo"]').click()
            page.wait_for_timeout(500)
            check(api_json(BASE, "GET", "/api/integrations/github")["default_repo"] == "owner/repo", "default repo not saved")
            page.locator('[data-action="github-test"]').click()
            page.wait_for_selector("#github-result .pill--ok", timeout=6000)
            page.wait_for_timeout(350)
            check("@octo" in page.locator(".integration-card").inner_text(), "GitHub login missing after test")
            check("Недоступно в этой сборке" in page.locator("#settingsContent").inner_text(), "mail honesty badge missing")
            wait_toasts_gone(page, 6000)
            page.locator(".settings-content").evaluate("el => el.scrollTo(0, 0)")
            screenshot(page, screens, "S10-integrations.png")
            log("GitHub integration verified")

            # ---- Memory: add, duplicate error, screenshot.
            open_section(page, "memory")
            check("Пока пусто" in page.locator("#settingsContent").inner_text(), "memory should start empty")
            page.locator("#memoryInput").fill("люблю зелёный чай")
            page.locator("#memoryInput").press("Enter")
            page.wait_for_selector(".memory-row")
            check("люблю зелёный чай" in page.locator(".memory-row").inner_text(), "memory row missing")
            page.wait_for_timeout(350)
            page.locator("#memoryInput").fill("люблю зелёный чай")
            page.locator("#memoryInput").press("Enter")
            page.wait_for_timeout(450)
            check(page.locator(".toast--error").count() >= 1, "duplicate memory should raise an error toast")
            dismiss_error_toasts(page)
            log("memory add/duplicate verified")

            # ---- About: version + replay onboarding modal (cancel only).
            open_section(page, "about")
            about_text = page.locator("#settingsContent").inner_text()
            check("Qwark 0.2.0" in about_text and "Rust" in about_text, "about content missing")
            check("Порядок провайдеров" not in about_text, "provider order row should be gone from About")
            page.locator('[data-action="replay-onboarding"]').click()
            page.wait_for_selector(".modal-card")
            check("знакомство" in page.locator("#modalTitle").inner_text().lower(), "replay onboarding confirm missing")
            page.locator('.modal-card [data-action="modal-cancel"]').click()
            page.wait_for_selector(".modal-card", state="detached")
            check(api_json(BASE, "GET", "/api/bootstrap")["onboarding_done"] is True, "cancel must not reset onboarding")
            wait_toasts_gone(page, 6000)
            screenshot(page, screens, "S13-about.png")

            # Escape closes settings and returns focus to the corner mascot.
            page.keyboard.press("Escape")
            page.wait_for_selector(".mascot-dock")
            page.wait_for_selector(".panel", state="detached")
            check("mascot-dock" in (page.evaluate("document.activeElement && document.activeElement.className") or ""), "focus did not return to mascot")
            page.locator(".mascot-dock").click()
            page.wait_for_selector(".panel")
            page.wait_for_timeout(500)
            check(page.locator(".chat-empty").count() == 1, "new panel should show the empty state")
            check("На связи" in page.locator("#panelStatus").inner_text(), "panel should be idle after muting speech")
            log("settings walkthrough completed")

            # ============================================================
            # Chat core loop
            # ============================================================
            before = assistant_count(page)
            page.locator('.chat-empty [data-action="send-suggestion"]', has_text="Прогноз в Москве").click()
            weather_reply = wait_for_reply(page, before)
            check("Москва" in weather_reply and "-7 °C" in weather_reply and "облачно" in weather_reply, f"weather reply unexpected: {weather_reply}")
            log("weather command verified")

            page.locator('[data-action="new-chat"]').click()
            page.wait_for_selector(".chat-empty")
            reply = send(page, "Который час?")
            check(reply.startswith("Сейчас "), f"time reply unexpected: {reply}")
            reply = send(page, "Посчитай (12 + 8) * 3")
            check("60" in reply, f"math reply unexpected: {reply}")
            reply = send(page, "Мне немного грустно")
            check("Иван" in reply and "Я рядом" in reply, f"empathy reply unexpected: {reply}")
            reply = send(page, "Расскажи о космосе")
            check(reply == LONG_ANSWER, f"LLM streamed reply unexpected: {reply!r}")
            with mock.lock:
                groq_requests = [r for r in mock.llm_requests if r["auth"] == VALID_GROQ_KEY and r["body"].get("stream") is True]
            check(bool(groq_requests), "Groq mock never received a streaming request")
            last_body = groq_requests[-1]["body"]
            system_prompt = last_body["messages"][0]["content"]
            check("люблю зелёный чай" in system_prompt, "memory was not injected into the model system prompt")
            check("Иван" in system_prompt, "user name was not injected into the model system prompt")
            check(last_body["messages"][-1]["content"] == "Расскажи о космосе", "last user message missing from model request")
            log("free-form streamed answer + prompt injection verified")

            # Copy action.
            last_copy = page.locator(".msg--assistant").last.locator('[data-action="copy-message"]')
            last_copy.click()
            page.wait_for_timeout(300)
            check("Скопировано" in last_copy.inner_text(), "copy button did not confirm")
            check(page.evaluate("navigator.clipboard.readText()") == LONG_ANSWER, "clipboard text mismatch")
            page.wait_for_timeout(200)
            screenshot(page, screens, "S03-chat.png")
            # With the default volume 0, Replay is silent and explains how to turn sound on.
            page.locator(".msg--assistant").last.locator('[data-action="replay"]').click()
            page.wait_for_selector(".toast--info", timeout=4000)
            info_toast = page.locator(".toast--info").last.inner_text()
            check("Громкость голоса на нуле" in info_toast, f"volume-zero hint unexpected: {info_toast!r}")
            check(page.locator("#sendBtn.is-stop").count() == 0, "replay at volume 0 must not start playback")
            wait_toasts_gone(page, 7000)

            reply = send(page, "Поставь таймер на 5 минут")
            check("5 мин" in reply, f"timer reply unexpected: {reply}")
            reply = send(page, "Запомни: меня зовут Иван")
            check("Запомнил" in reply, f"remember reply unexpected: {reply}")
            log("timer + remember verified")

            # Copy, edit and resend your own messages (the edited turn replaces its branch).
            target_user = page.locator(".msg--user").nth(3)
            user_copy = target_user.locator('[data-action="copy-message"]')
            check(user_copy.count() == 1, "a sent user message is missing its Copy button")
            check(target_user.locator('[data-action="edit-message"]').count() == 1, "a sent user message is missing its Edit button")
            check(user_copy.inner_text().strip() == "Копировать", f"user copy label unexpected: {user_copy.inner_text()!r}")
            user_copy.click()
            page.wait_for_timeout(300)
            check("Скопировано" in user_copy.inner_text(), "user copy button did not confirm")
            check(page.evaluate("navigator.clipboard.readText()") == "Расскажи о космосе", "user message clipboard text mismatch")
            log("copy of a user message verified")

            # A draft typed before editing is kept aside and restored when the edit is cancelled.
            page.locator("#composerInput").fill("черновик")
            target_user.locator('[data-action="edit-message"]').click()
            page.wait_for_selector("#composerEditing:not([hidden])")
            check(page.locator("#composerInput").input_value() == "Расскажи о космосе", "Edit did not put the message into the composer")
            check("Редактирование сообщения" in page.locator("#composerEditing").inner_text(), f"editing bar text unexpected: {page.locator('#composerEditing').inner_text()!r}")
            check(page.locator(".msg--user.is-editing").count() == 1, "the edited message should be highlighted")
            check(page.locator("#sendBtn").get_attribute("aria-label") == "Сохранить и отправить", "send button should switch to edit-send while editing")
            screenshot(page, screens, "S03-chat-edit.png")
            # Esc cancels editing, restores the previous draft and leaves the conversation alone.
            page.locator("#composerInput").fill("испорченный черновик")
            page.locator("#composerInput").press("Escape")
            page.wait_for_selector("#composerEditing", state="hidden")
            check(page.locator(".msg--user.is-editing").count() == 0, "Escape should leave editing mode")
            check(page.locator("#composerInput").input_value() == "черновик", "Escape should restore the draft that was in the composer before editing")
            check(page.locator(".msg--user").count() == 6 and page.locator(".msg--assistant").count() == 6, "cancelling an edit must not touch the conversation")
            # The Cancel button in the editing bar does the same, then edit for real and resend.
            target_user.locator('[data-action="edit-message"]').click()
            page.wait_for_selector("#composerEditing:not([hidden])")
            page.locator('#composerEditing [data-action="cancel-edit"]').click()
            page.wait_for_selector("#composerEditing", state="hidden")
            check(page.locator("#composerInput").input_value() == "черновик", "Cancel should restore the draft from before editing")
            page.locator("#composerInput").fill("")
            target_user.locator('[data-action="edit-message"]').click()
            page.wait_for_selector("#composerEditing:not([hidden])")
            page.locator("#composerInput").fill("Расскажи о звёздах")
            # Replies before the edited message stay; that one and everything after it are replaced.
            kept_replies = int(page.evaluate("""() => {
              const rows = [...document.querySelectorAll('#messages .msg')];
              const at = rows.findIndex((r) => r.classList.contains('is-editing'));
              return rows.slice(0, Math.max(at, 0)).filter((r) => r.classList.contains('msg--assistant')).length;
            }"""))
            check(kept_replies == 3, f"expected three replies before the edited message, got {kept_replies}")
            page.locator("#composerInput").press("Enter")
            # wait_for_reply(n) waits for n + 1 finished replies: the kept ones plus the new one.
            edited_reply = wait_for_reply(page, kept_replies)
            check(edited_reply == LONG_ANSWER, f"edited reply unexpected: {edited_reply!r}")
            check(page.locator("#composerEditing").is_hidden(), "the editing bar should hide after resending")
            user_texts = page.locator(".msg--user .bubble-text").all_inner_texts()
            check(user_texts == ["Который час?", "Посчитай (12 + 8) * 3", "Мне немного грустно", "Расскажи о звёздах"], f"edited branch user messages unexpected: {user_texts}")
            check(page.locator(".msg--assistant").count() == 4, "the edited branch should keep exactly four replies")
            messages_text = page.locator("#messages").inner_text()
            check("Поставь таймер" not in messages_text and "Запомни: меня зовут Иван" not in messages_text, "messages after the edited one should be gone")
            with mock.lock:
                edit_requests = [r for r in mock.llm_requests if r["auth"] == VALID_GROQ_KEY and r["body"].get("stream") is True]
            edit_history = [m for m in edit_requests[-1]["body"]["messages"] if m["role"] != "system"]
            history_texts = [m["content"] for m in edit_history]
            check(edit_history[-1]["role"] == "user" and edit_history[-1]["content"] == "Расскажи о звёздах", f"edited prompt missing from the model request: {edit_history}")
            check(all("Расскажи о космосе" not in t and "Поставь таймер" not in t and "Запомни: меня зовут Иван" not in t for t in history_texts), f"the replaced branch leaked into the model context: {history_texts}")
            stored = page.evaluate("""async () => {
              const list = await fetch('/api/conversations').then((r) => r.json());
              const conv = list.conversations.find((c) => c.title.includes('Который час'));
              if (!conv) return null;
              const data = await fetch(`/api/conversations/${conv.id}/messages`).then((r) => r.json());
              return data.messages.map((m) => `${m.role}:${m.content}`);
            }""")
            check(stored is not None and len(stored) == 8, f"persisted edited conversation unexpected: {stored}")
            check(stored[6] == "user:Расскажи о звёздах" and stored[7].startswith("assistant:Космос"), f"persisted edited branch unexpected: {stored}")
            log("edit & resend of a user message verified (branch replaced in the UI, the model context and SQLite)")

            # Power confirmation cancel via buttons — never confirm a real shutdown in E2E.
            page.locator('[data-action="new-chat"]').click()
            page.wait_for_selector(".chat-empty")
            reply = send(page, "Выключи компьютер")
            check("подтверждаю" in reply and page.locator(".confirm-box").count() == 1, "power confirmation box missing")
            cancel_button = page.locator('.confirm-box [data-action="confirm-pending"][data-text="отмена"]')
            check(cancel_button.count() == 1, "cancel button missing in confirmation box")
            before = assistant_count(page)
            cancel_button.click()
            reply = wait_for_reply(page, before)
            check("Отменил" in reply, f"cancel reply unexpected: {reply}")
            check(page.locator(".confirm-box").count() == 0, "confirmation box should disappear after cancel")
            log("power confirmation cancel verified")

            # GitHub issue creation through the Confirm button against the mock server.
            page.locator('[data-action="new-chat"]').click()
            page.wait_for_selector(".chat-empty")
            reply = send(page, "Создай issue в owner/repo: Починить тесты")
            check(page.locator(".confirm-box").count() == 1, "GitHub issue confirmation box missing")
            before = assistant_count(page)
            page.locator('.confirm-box [data-action="confirm-pending"][data-text="подтверждаю"]').click()
            reply = wait_for_reply(page, before)
            check("https://github.com/owner/repo/issues/1" in reply, f"issue created reply unexpected: {reply}")
            with mock.lock:
                created = list(mock.created_issues)
            check(created and created[-1]["title"] == "Починить тесты" and created[-1]["owner"] == "owner" and created[-1]["repo"] == "repo", f"mock issue not created correctly: {created}")
            log("GitHub issue confirm button verified")

            # Stop a live stream.
            page.locator('[data-action="new-chat"]').click()
            page.wait_for_selector(".chat-empty")
            before = assistant_count(page)
            page.locator("#composerInput").fill("Расскажи длинный ответ")
            page.locator("#composerInput").press("Enter")
            page.wait_for_selector(".msg.is-streaming.has-text .bubble-text", timeout=5000)
            wait_until(page, "document.querySelector('.msg.is-streaming.has-text .bubble-text').innerText.length > 0", timeout=5000)
            check(page.locator("#sendBtn.is-stop").count() == 1, "send button did not switch to Stop while streaming")
            page.locator("#sendBtn").click()
            wait_until(page, "document.querySelector('#sendBtn.is-stop') === null", timeout=5000)
            page.wait_for_timeout(200)
            check(page.locator(".msg--assistant.is-stopped").count() == 1, "stopped bubble missing after Stop")
            partial = page.locator(".msg--assistant.is-stopped .bubble-text").inner_text()
            check("часть" in partial, f"partial answer should be kept after Stop: {partial!r}")
            page.wait_for_timeout(600)
            check(page.locator(".msg--assistant.is-stopped .bubble-text").inner_text() == partial, "stream continued after Stop")
            log("Stop streaming verified")

            # History drawer: open, screenshot, load, delete.
            page.locator('[data-action="open-history"]').click()
            page.wait_for_selector("#historyDrawer")
            wait_until(page, "document.querySelectorAll('#historyDrawer .history-row').length >= 5", timeout=5000)
            rows_before = page.locator("#historyDrawer .history-row").count()
            screenshot(page, screens, "S04-history.png")
            page.locator("#historyDrawer .history-row:not(.is-current) .history-open").first.click()
            wait_until(page, "document.querySelectorAll('.msg--assistant').length >= 1", timeout=6000)
            page.wait_for_timeout(400)
            check(page.locator("#historyDrawer").count() == 0, "drawer should close after loading a conversation")
            check(page.locator(".msg").count() >= 2, "loaded conversation has no messages")
            page.locator('[data-action="open-history"]').click()
            wait_until(page, "document.querySelectorAll('#historyDrawer .history-row').length >= 5", timeout=5000)
            page.locator("#historyDrawer .history-row:not(.is-current) .history-delete").first.click()
            page.wait_for_selector(".modal-card")
            check("Удалить этот диалог" in page.locator("#modalTitle").inner_text(), "delete conversation modal title missing")
            page.locator('[data-action="modal-confirm"]').click()
            page.wait_for_selector(".modal-card", state="detached")
            wait_until(page, "(n) => document.querySelectorAll('#historyDrawer .history-row').length === n", arg=rows_before - 1, timeout=5000)
            page.locator('#historyDrawer .drawer-head [data-action="close-history"]').click()
            page.wait_for_selector("#historyDrawer", state="detached")
            check(page.locator("#composerInput").count() == 1, "composer missing after closing history")
            log("history load/delete verified")

            # ============================================================
            # Second settings visit: schedules, memory list, export, search, design page
            # ============================================================
            page.locator('[data-action="open-settings"]').click()
            page.wait_for_selector("#settingsHeading")
            open_section(page, "automation")
            page.wait_for_selector(".schedule-row")
            check("Таймер" in page.locator(".schedule-row").inner_text() and "5 мин" in page.locator(".schedule-row").inner_text(), "timer row missing in automation")
            # Autostart card: switch is wired to the real per-user Windows Run key. The browser
            # harness never flips it (the native smoke test does the real on/off round-trip).
            autostart_switch = page.locator('[data-action="toggle-autostart"]')
            check(autostart_switch.count() == 1 and autostart_switch.get_attribute("role") == "switch", "autostart switch missing in automation")
            check("Запуск при входе в Windows" in page.locator("#settingsContent").inner_text(), "autostart card title missing")
            check(api_json(BASE, "GET", "/api/autostart")["supported"] is True, "autostart should be supported on Windows")
            wait_toasts_gone(page, 6000)
            page.locator(".settings-content").evaluate("el => el.scrollTo(0, 0)")
            screenshot(page, screens, "S11-automation.png")
            page.locator('[data-action="schedule-delete"]').first.click()
            wait_until(page, "document.querySelectorAll('.schedule-row').length === 0", timeout=5000)
            check("Таймеров, будильников и напоминаний пока нет" in page.locator("#settingsContent").inner_text(), "empty schedule message missing")
            wait_toasts_gone(page, 5000)

            open_section(page, "memory")
            wait_until(page, "document.querySelectorAll('.memory-row').length === 2", timeout=5000)
            memory_text = page.locator("#settingsContent").inner_text()
            check("люблю зелёный чай" in memory_text and "меня зовут Иван" in memory_text, "memory rows missing in settings")
            # Export excludes secrets.
            with page.expect_download() as download_info:
                page.locator('[data-action="export-data"]').click()
            download = download_info.value
            export_path = temp_root / "export.json"
            download.save_as(str(export_path))
            check(download.suggested_filename.startswith("qwark-export-") and download.suggested_filename.endswith(".json"), "unexpected export filename")
            export_raw = export_path.read_text(encoding="utf-8")
            export_data = json.loads(export_raw)
            check(export_data.get("secrets_included") is False, "export must declare secrets_included false")
            for secret in (VALID_GROQ_KEY, BAD_GROQ_KEY, GITHUB_TOKEN):
                check(secret not in export_raw, "secret leaked into export file")
            check(len(export_data["memories"]) == 2, "export should contain both memories")
            check(len(export_data["conversations"]) >= 3, "export should contain conversations")
            log("export verified (no secrets)")
            wait_toasts_gone(page, 5000)
            page.locator(".settings-content").evaluate("el => el.scrollTo(0, 0)")
            screenshot(page, screens, "S12-memory.png")

            # Settings search: matches across sections, empty state, clear.
            page.locator("#settingsSearch").fill("автозапуск")
            page.wait_for_timeout(300)
            check(page.locator(".search-summary").count() == 1 and "Запуск при входе в Windows" in page.locator("#settingsContent").inner_text(), "settings search did not find the autostart card")
            page.locator("#settingsSearch").fill("ключ")
            page.wait_for_timeout(300)
            check(page.locator(".search-summary").count() == 1 and page.locator(".search-group").count() >= 1, "settings search did not return grouped results")
            search_text = page.locator("#settingsContent").inner_text()
            check("API-ключ" in search_text and "Основной провайдер" not in search_text, "settings search missing matching items")
            check("Groq" not in search_text and "OpenRouter" not in search_text, "settings search leaked provider names")
            screenshot(page, screens, "S05-search.png")
            page.locator("#settingsSearch").fill("zzzzqqq")
            page.wait_for_timeout(300)
            check(page.locator(".search-empty").count() == 1, "empty search state missing")
            page.locator('.search-empty [data-action="settings-search-clear"]').click()
            page.wait_for_timeout(350)
            check(page.locator("#settingsSearch").input_value() == "" and page.locator(".search-empty").count() == 0, "clearing search did not restore the section")
            log("settings search verified")

            # Design-system check page via About.
            open_section(page, "about")
            page.locator('[data-action="open-design"]').click()
            page.wait_for_selector("#designHeading")
            check(page.locator(".swatch-card").count() >= 12 and page.locator(".mascot-sample").count() == 5, "design page is missing swatches or mascot states")
            screenshot(page, screens, "S15-design-dark.png")
            page.locator('[data-action="design-theme"][data-theme-value="light"]').click()
            page.wait_for_timeout(350)
            check(page.evaluate("document.documentElement.dataset.theme") == "light", "design light theme not applied")
            screenshot(page, screens, "S15-design-light.png")
            page.locator('[data-action="design-back"]').click()
            page.wait_for_selector(".mascot-dock")
            check(page.locator(".panel").count() == 0, "returning from design should show the closed stage")
            assert_clean(logs, "desktop dark context")
            ctx.close()
            log("desktop dark walkthrough complete")

            # ============================================================
            # Desktop / light / Russian — visual and functional check
            # ============================================================
            ctx = browser.new_context(viewport={"width": 1440, "height": 900}, color_scheme="light")
            page = ctx.new_page()
            logs = collect_logs(page)
            page.goto(BASE + "/", wait_until="networkidle")
            page.wait_for_selector(".mascot-dock")
            page.wait_for_timeout(500)
            check(page.evaluate("document.documentElement.dataset.theme || ''") == "", "system theme should not force an explicit theme attribute")
            screenshot(page, screens, "S02-light.png")
            page.locator('.invite-cta-row [data-action="open-panel"]').click()
            page.wait_for_selector(".panel")
            page.wait_for_timeout(450)
            before = assistant_count(page)
            page.locator("#composerInput").fill("Который час?")
            page.locator("#composerInput").press("Enter")
            reply = wait_for_reply(page, before)
            check(reply.startswith("Сейчас "), "light context time reply failed")
            reply = send(page, "Прогноз в Москве")
            check("Москва" in reply and "-7 °C" in reply, "light context weather reply failed")
            page.wait_for_timeout(300)
            screenshot(page, screens, "S03-chat-light.png")
            page.locator('.panel [data-action="open-settings"]').click()
            page.wait_for_selector("#settingsHeading")
            open_section(page, "appearance")
            screenshot(page, screens, "S06-appearance-light.png")
            open_section(page, "models")
            page.wait_for_selector('.key-card[data-key-card="api"] .key-mask')
            page.wait_for_timeout(250)
            check("7890" in page.locator('.key-card[data-key-card="api"]').inner_text(), "saved key should be visible as a mask in the new context")
            screenshot(page, screens, "S08-models-light.png")
            open_section(page, "voices")
            page.wait_for_selector(".voice-option")
            screenshot(page, screens, "S14-voices-light.png")
            open_section(page, "memory")
            wait_until(page, "document.querySelectorAll('.memory-row').length === 2", timeout=5000)
            screenshot(page, screens, "S12-memory-light.png")
            page.keyboard.press("Escape")
            page.wait_for_selector(".mascot-dock")
            assert_clean(logs, "desktop light context")
            ctx.close()
            log("desktop light context complete")

            # ============================================================
            # Mobile / dark / Russian — fresh onboarding server (390 px)
            # ============================================================
            mobile_onb_server = QwarkServer(binary, mobile_onb_data, mock_url, temp_root / "qwark-mobile-onboarding.log")
            servers.append(mobile_onb_server)
            ctx = browser.new_context(viewport={"width": 390, "height": 844}, color_scheme="dark", is_mobile=True, has_touch=True, device_scale_factor=1)
            page = ctx.new_page()
            logs = collect_logs(page)
            page.goto(mobile_onb_server.base + "/", wait_until="networkidle")
            page.wait_for_selector("#onboardingForm")
            page.wait_for_timeout(350)
            check(no_horizontal_overflow(page), "mobile onboarding overflows horizontally")
            screenshot(page, screens, "S01-mobile.png")
            page.locator(".onb-next").click()
            page.wait_for_selector('.onb-step[data-step="2"]')
            page.wait_for_timeout(300)
            check(no_horizontal_overflow(page), "mobile onboarding step 2 overflows horizontally")
            screenshot(page, screens, "S01-step2-mobile.png")
            assert_clean(logs, "mobile onboarding context")
            ctx.close()
            mobile_onb_server.stop()
            servers.remove(mobile_onb_server)
            log("mobile onboarding screenshots complete")

            # ============================================================
            # System-language auto-detection: a fresh database on a Russian
            # Windows starts with the Russian interface, voice and preselected
            # onboarding language without any user action.
            # ============================================================
            auto_data = temp_root / "auto-language-data"
            auto_server = QwarkServer(binary, auto_data, mock_url, temp_root / "qwark-auto-language.log", extra_env={"QWARK_SYSTEM_LANGUAGE": "ru"})
            servers.append(auto_server)
            auto_boot = api_json(auto_server.base, "GET", "/api/bootstrap")
            check(auto_boot["info"]["system_language"] == "ru", f"system language not reported: {auto_boot['info'].get('system_language')}")
            check(auto_boot["settings"]["ui.interface_language"] == "ru", "fresh database did not adopt the system language")
            check(auto_boot["settings"]["speech.voice_language"] == "ru" and auto_boot["settings"]["speech.voice"] == "ru-dmitri", "voice did not follow the system language")
            check(auto_boot["settings"]["speech.volume"] == 0, "volume default should stay 0")
            ctx = browser.new_context(viewport={"width": 1440, "height": 900}, color_scheme="dark")
            page = ctx.new_page()
            logs = collect_logs(page)
            page.goto(auto_server.base + "/", wait_until="networkidle")
            page.wait_for_selector("#onboardingForm")
            wait_until(page, "document.documentElement.lang === 'ru'", timeout=4000)
            check("Кварк" in page.title(), f"auto-language onboarding should be Russian: {page.title()!r}")
            check(page.locator('input[name="onbMode"][value="keys"]').count() == 1, "Russian onboarding form missing")
            page.locator('input[name="onbMode"][value="keys"]').check(force=True)
            page.locator(".onb-next").click()
            page.wait_for_selector('.onb-step[data-step="2"]')
            check(page.locator('input[name="onbLang"]:checked').get_attribute("value") == "ru", "Russian should be preselected on a Russian system")
            screenshot(page, screens, "S01-auto-ru.png")
            assert_clean(logs, "auto-language context")
            ctx.close()
            auto_server.stop()
            servers.remove(auto_server)
            log("system-language auto-detection verified (ru)")

            # ============================================================
            # Mobile / dark / Russian — main server, speech APIs unavailable
            # ============================================================
            ctx = browser.new_context(viewport={"width": 390, "height": 844}, color_scheme="dark", is_mobile=True, has_touch=True, device_scale_factor=1)
            ctx.add_init_script("""
              try { Object.defineProperty(window, 'SpeechRecognition', { value: undefined, configurable: true }); } catch (e) {}
              try { Object.defineProperty(window, 'webkitSpeechRecognition', { value: undefined, configurable: true }); } catch (e) {}
            """)
            page = ctx.new_page()
            logs = collect_logs(page)
            page.goto(BASE + "/", wait_until="networkidle")
            page.wait_for_selector(".mascot-dock")
            page.wait_for_timeout(500)
            check(no_horizontal_overflow(page), "mobile stage overflows horizontally")
            screenshot(page, screens, "S02-mobile.png")
            page.locator(".mascot-dock").click()
            page.wait_for_selector(".panel")
            page.wait_for_timeout(500)
            box = page.locator(".panel").bounding_box()
            check(box is not None and abs(box["x"]) < 1 and abs(box["y"]) < 1 and abs(box["width"] - 390) < 1 and abs(box["height"] - 844) < 1, f"mobile panel is not a full-screen sheet: {box}")
            screenshot(page, screens, "S03-mobile-empty.png")
            reply = send(page, "Который час?")
            check(reply.startswith("Сейчас "), "mobile time reply failed")
            page.wait_for_timeout(300)
            screenshot(page, screens, "S03-mobile-chat.png")
            page.locator("#micBtn").click()
            page.wait_for_selector(".toast--error", timeout=4000)
            toast_text = page.locator(".toast--error").last.inner_text()
            check("недоступен" in toast_text.lower() or "напишите сообщение" in toast_text.lower(), f"mobile unsupported-voice toast missing: {toast_text}")
            screenshot(page, screens, "S03-mobile-mic-unsupported.png")
            check(page.locator("#micBtn").get_attribute("aria-pressed") == "false", "mic button should not stay pressed when speech is unsupported")
            dismiss_error_toasts(page)
            page.locator('.panel [data-action="open-settings"]').click()
            page.wait_for_selector("#settingsHeading")
            page.wait_for_timeout(350)
            check(no_horizontal_overflow(page), "mobile settings overflows horizontally")
            screenshot(page, screens, "S05-mobile-communication.png")
            open_section(page, "speech")
            page.wait_for_timeout(300)
            check(no_horizontal_overflow(page), "mobile speech settings overflows horizontally")
            screenshot(page, screens, "S07-mobile-speech.png")
            open_section(page, "models")
            page.wait_for_selector('.key-card[data-key-card="api"]')
            page.wait_for_selector('.key-card[data-key-card="local"]')
            page.wait_for_timeout(350)
            check(no_horizontal_overflow(page), "mobile models settings overflows horizontally")
            screenshot(page, screens, "S08-mobile-models.png")
            page.locator('[data-action="settings-close"]').click()
            page.wait_for_selector(".mascot-dock")
            check(page.locator(".panel").count() == 0, "closing mobile settings should return to the closed stage")
            assert_clean(logs, "mobile main context")
            ctx.close()
            log("mobile context complete")

            browser.close()
            browser = None

        # Final server-side assertions.
        boot = api_json(BASE, "GET", "/api/bootstrap")
        check(boot["onboarding_done"] is True, "final bootstrap says onboarding incomplete")
        check(boot["settings"]["speech.volume"] == 0, "speech volume should still be the silent default 0")
        check(boot["settings"]["speech.voice"] == "ru-dmitri", "selected voice lost")
        check(boot["settings"]["ui.interface_language"] == "ru", "interface language lost")
        check(len(boot["voices"]) == 20, "expected twenty neural voices in bootstrap")
        check(boot["info"]["tts_available"] is True, "Piper runtime should be reported available in the harness")
        check(len(boot["memories"]) == 2, "expected two memories at the end")
        check(boot["schedules"] == [], "schedule list should be empty after deleting the timer")
        secrets_state = api_json(BASE, "GET", "/api/secrets")
        check(secrets_state["configured"] is True and secrets_state["key"]["last4"] == "7890", "final key state unexpected")
        check(VALID_GROQ_KEY not in json.dumps(secrets_state), "secret overview leaked the full key")
        main_server.stop()
        servers.remove(main_server)
        log("final API assertions passed")
        log("ALL E2E CHECKS PASSED")
        return 0
    except Exception as error:  # noqa: BLE001
        log(f"E2E FAILED: {error}")
        try:
            if browser is not None:
                browser.close()
        except Exception:
            pass
        for server in servers:
            log_path = getattr(server, "log_path", None)
        return 1
    finally:
        for server in servers:
            try:
                server.stop()
            except Exception:
                pass
        try:
            mock_server.shutdown()
            mock_server.server_close()
        except Exception:
            pass
        if os.environ.get("QWARK_E2E_KEEP") != "1":
            shutil.rmtree(temp_root, ignore_errors=True)
        else:
            log(f"kept temporary directory: {temp_root}")


if __name__ == "__main__":
    sys.exit(main())
