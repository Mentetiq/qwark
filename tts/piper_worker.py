"""Persistent Piper neural-TTS worker for Qwark.

Qwark's Rust side starts this script with the project's Python environment and
keeps it alive, so each voice model is loaded once and every later utterance is
synthesized in a fraction of a second. The protocol is one JSON object per line
on stdin/stdout:

    -> {"id": 1, "text": "Hello", "model": "C:/.../en_US-ryan-medium.onnx",
        "length_scale": 1.0, "noise_scale": 0.667, "noise_w_scale": 0.8}
    <- {"id": 1, "ok": true, "sample_rate": 22050, "pcm": "<base64 s16le mono>"}
    <- {"id": 1, "ok": false, "error": "..."}

Anything the libraries print is redirected to stderr so stdout stays a clean
protocol channel.
"""
from __future__ import annotations

import base64
import json
import logging
import sys

MAX_LOADED_VOICES = 3


def main() -> None:
    logging.basicConfig(stream=sys.stderr, level=logging.ERROR)
    proto_out = sys.stdout
    # Native libraries occasionally write notices to stdout; keep the protocol clean.
    sys.stdout = sys.stderr
    try:
        from piper_tts import PiperVoice, SynthesisConfig
    except Exception as exc:  # noqa: BLE001
        proto_out.write(json.dumps({"id": None, "ok": False, "error": f"piper_tts import failed: {exc}"}) + "\n")
        proto_out.flush()
        return

    voices: dict[str, object] = {}
    for raw in sys.stdin:
        raw = raw.strip()
        if not raw:
            continue
        try:
            req = json.loads(raw)
        except Exception:  # noqa: BLE001
            continue
        rid = req.get("id")
        try:
            model = str(req["model"])
            text = str(req.get("text", "")).strip()
            if not text:
                raise ValueError("empty text")
            voice = voices.get(model)
            if voice is None:
                if len(voices) >= MAX_LOADED_VOICES:
                    voices.clear()
                voice = PiperVoice.load(model)
                voices[model] = voice
            cfg = SynthesisConfig(
                length_scale=float(req.get("length_scale", 1.0)),
                noise_scale=float(req.get("noise_scale", 0.667)),
                noise_w_scale=float(req.get("noise_w_scale", 0.8)),
                normalize_audio=True,
                volume=1.0,
            )
            pcm = b"".join(
                chunk.audio_int16_bytes
                for chunk in voice.synthesize(text, syn_config=cfg)
                if chunk.audio_int16_bytes
            )
            if not pcm:
                raise RuntimeError("no audio produced")
            sample_rate = int(getattr(voice.config, "sample_rate", 22050))
            proto_out.write(
                json.dumps(
                    {
                        "id": rid,
                        "ok": True,
                        "sample_rate": sample_rate,
                        "pcm": base64.b64encode(pcm).decode("ascii"),
                    }
                )
                + "\n"
            )
        except Exception as exc:  # noqa: BLE001
            proto_out.write(
                json.dumps({"id": rid, "ok": False, "error": f"{type(exc).__name__}: {exc}"[:500]})
                + "\n"
            )
        proto_out.flush()


if __name__ == "__main__":
    main()
