"""Hears "Hey Noca" and passes the command on to the NOCA app.

The name is recognised on this laptop, while the person is still talking. Only after NOCA was called (or asked
something) is that one sentence turned into text, on the person's own server (NVIDIA Parakeet) or, without a server,
on this laptop. No sound is saved. Commands come in as JSON on stdin, events go out as JSON on stdout.

Usage: python voice.py LANGUAGE [SPEECH_SERVER_URL]
"""
import json, os, queue, re, sys, threading, time, urllib.request
from concurrent.futures import ThreadPoolExecutor

RATE, BLOCK = 16000, 480      # 30 ms blocks
END = 20                      # blocks of silence that end a sentence (0.6 s)
EARLY = 45                    # blocks after which the name is checked, while the person still talks
HEY = r"^\W*(?:hey|hay|hi|high|hello|okay|ok)\W*"
WAKE = re.compile(HEY + r"(?:k?no+[rw]?\W?[ck]+h?(?:i?ah?|er|ar)|know?\W?car)\b\W*", re.I)

audio, pool = queue.Queue(), ThreadPoolExecutor(3)
state = {"lang": "en", "mute": False, "open": False}
models = {}


def emit(kind, **data):
    print(json.dumps({"type": kind, **data}, ensure_ascii=False), flush=True)


def commands():
    for line in sys.stdin:
        c = json.loads(line)
        if "file" in c: feed(c.pop("file"))
        state.update(c)
    os._exit(0)


def feed(path):
    """Test input: a sound file goes through the same steps as the microphone, in real time."""
    from faster_whisper.audio import decode_audio
    sound = np.concatenate([np.zeros(RATE // 2), decode_audio(path, sampling_rate=RATE), np.zeros(RATE * 2)]).astype("float32")
    def play():
        for i in range(0, len(sound) - BLOCK, BLOCK):
            audio.put(sound[i:i + BLOCK]); time.sleep(BLOCK / RATE)
    threading.Thread(target=play, daemon=True).start()


def whisper(name, sound, lang, hint=None):
    if name not in models:
        models[name] = WhisperModel(name, device="cpu", compute_type="int8", cpu_threads=6, local_files_only=True)
    parts, _ = models[name].transcribe(sound, language=lang, beam_size=1, vad_filter=True, hotwords=hint, temperature=0,
                                       without_timestamps=True, condition_on_previous_text=False)
    return " ".join(p.text.strip() for p in parts if p.no_speech_prob < 0.6).strip()


def called(sound):
    """What was said after "Hey Noca", or None when NOCA was not called."""
    text = whisper("base", sound, "en")
    # The hint helps with a short "Hi Noca", but hides the name in long sentences.
    if not WAKE.match(text) and re.match(HEY, text, re.I): text = whisper("base", sound, "en", "Hey Noca")
    return WAKE.sub("", text, count=1) if WAKE.match(text) else None


def understand(sound):
    if server and state["lang"] != "bn":  # Parakeet knows European languages only
        try:
            data = (np.clip(sound, -1, 1) * 32767).astype("<i2").tobytes()
            with urllib.request.urlopen(urllib.request.Request(server, data=data), timeout=6) as r:
                return json.load(r)["text"]
        except Exception:
            pass  # no connection: carry on with the slower way on this laptop
    return whisper("small", sound, state["lang"])


server = sys.argv[2] if len(sys.argv) > 2 else ""
state["lang"] = sys.argv[1] if len(sys.argv) > 1 else "en"
sys.stdin.reconfigure(encoding="utf-8")
sys.stdout.reconfigure(encoding="utf-8")
try:
    import numpy as np
    import sounddevice as sd
    from faster_whisper import WhisperModel
    whisper("base", np.zeros(RATE, "float32"), "en")
    threading.Thread(target=commands, daemon=True).start()
    mic = sd.InputStream(samplerate=RATE, blocksize=BLOCK, channels=1, dtype="float32",
                         callback=lambda d, *_: None if state["mute"] else audio.put(d[:, 0].copy()))
    mic.start()
except Exception as e:
    emit("error", text=f"Voice could not start: {e}")
    sys.exit(1)

emit("listening")
noise, before, spoken, loud, quiet, check, direct, guess = 0.004, [], [], 0, 0, None, False, None
while True:
    block = audio.get()
    level = float(np.sqrt(np.mean(block ** 2)))
    is_loud = level > max(0.008, noise * 3)
    if not spoken:
        if not is_loud: noise = 0.97 * noise + 0.03 * level
        before = (before + [block])[-12:]
        loud = loud + 1 if is_loud else 0
        if loud >= 4:
            spoken, before, quiet, check, direct, guess = before, [], 0, None, state["open"], None
            if direct: emit("hearing")
        continue
    spoken.append(block)
    quiet = 0 if is_loud else quiet + 1
    if not direct and check is None and len(spoken) == EARLY: check = pool.submit(called, np.concatenate(spoken))
    # Start turning speech into text in the first short pause. If the person goes on talking, that try is thrown away.
    if is_loud: guess = None
    elif quiet == 8 and (direct or (check and check.done() and check.result() is not None)):
        guess = pool.submit(understand, np.concatenate(spoken))
    if quiet < END and len(spoken) < 1000: continue
    ended, sound = time.time(), np.concatenate(spoken)
    more = len(spoken) > EARLY + END  # something was said after the early check
    spoken, loud, quiet = [], 0, 0
    if direct:
        emit("understanding")
        emit("text", text=guess.result() if guess else understand(sound), ms=round((time.time() - ended) * 1000))
        continue
    # Ask the server only once the laptop has heard the name.
    rest = check.result() if check else called(sound)
    if rest is None: continue
    emit("wake", more=bool(rest) or more, ms=round((time.time() - ended) * 1000))
    if rest or more:
        text = guess.result() if guess else understand(sound)
        emit("text", text=WAKE.sub("", text, count=1) if WAKE.match(text) else re.sub(HEY + r"\w+\W*", "", text, count=1, flags=re.I),
             ms=round((time.time() - ended) * 1000))
