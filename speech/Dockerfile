# Speech to text with NVIDIA Parakeet TDT 0.6B v3 (25 European languages), on the processor.
FROM python:3.12-slim
RUN pip install --no-cache-dir sherpa-onnx numpy && useradd -m speech
ADD https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2 /tmp/m.tar.bz2
RUN python -c "import tarfile; tarfile.open('/tmp/m.tar.bz2').extractall('/tmp/m', filter='data')" \
 && mv /tmp/m/* /model && rm -rf /tmp/m /tmp/m.tar.bz2 /model/test_wavs && chmod -R a+rX /model
COPY server.py /app/server.py
USER speech
CMD ["python", "/app/server.py"]
