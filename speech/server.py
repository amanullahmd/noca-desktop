"""POST 16 kHz mono 16-bit sound to /, get the text back. Nothing is stored or logged."""
import json, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import numpy as np
import sherpa_onnx

M = "/model/"
asr = sherpa_onnx.OfflineRecognizer.from_transducer(
    encoder=M + "encoder.int8.onnx", decoder=M + "decoder.int8.onnx", joiner=M + "joiner.int8.onnx",
    tokens=M + "tokens.txt", model_type="nemo_transducer", num_threads=3)
one = threading.Lock()


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def answer(self, code, data):
        body = json.dumps(data, ensure_ascii=False).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        self.answer(200, {"ready": True})

    def do_POST(self):
        size = int(self.headers.get("Content-Length", 0))
        if not 0 < size <= 16000 * 2 * 40:
            self.close_connection = True
            return self.answer(413, {"error": "Send up to 40 seconds of sound."})
        sound = np.frombuffer(self.rfile.read(size), dtype="<i2").astype("float32") / 32768
        start = time.time()
        with one:
            stream = asr.create_stream()
            stream.accept_waveform(16000, sound)
            asr.decode_stream(stream)
        self.answer(200, {"text": stream.result.text.strip(), "ms": round((time.time() - start) * 1000)})

    def log_message(self, *_):
        pass


ThreadingHTTPServer(("0.0.0.0", 6081), Handler).serve_forever()
